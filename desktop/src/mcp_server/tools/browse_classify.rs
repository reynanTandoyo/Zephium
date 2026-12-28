//! What a step of an outside AI app on a page counts as (T-1091): an ordinary
//! step, one that always waits for the person (a form submit, a sign-in, a
//! purchase), or one Zephium never takes (anything on a payment page).
//!
//! Pure: it judges the readout alone. The readout names no forms and no submit
//! buttons, so the only button of a page with fields counts as one; every
//! other submit is recognised by the page rules, whose verdict `browse_act`
//! adds to this one.
#![cfg(feature = "work-product")]

use zephium_agentic::{names_any as names, names_payment_card as names_card};
use zephium_work_composition::page_assist::core::actions::Verb;
use zephium_work_composition::page_assist::port::{FieldKind, Passage, Readout, Role};

/// Why a step waits for the person.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Reason {
    Submit,
    SignIn,
    Purchase,
}

impl Reason {
    /// The closed sentence on the approval card.
    pub(crate) fn text(self) -> &'static str {
        match self {
            Self::Submit => "This may submit, send, save or delete something.",
            Self::SignIn => "This page asks for a password or a code.",
            Self::Purchase => "This may buy or pay for something.",
        }
    }
}

/// What a step counts as.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ActClass {
    Plain,
    /// The person decides.
    Outward(Reason),
    /// The page takes a payment card: no step runs there.
    PaymentPage,
}

/// What the page embeds that its readout does not show.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum Embedded {
    #[default]
    None,
    /// A frame no one read, such as a map, a video or a card form.
    Unread,
    /// A frame of a known payment provider.
    Payment,
}

/// Words of buying and paying, matched as whole words: English and the
/// shipped languages with spaces between words (German, Spanish, French,
/// Italian, Brazilian Portuguese, Russian, Turkish, Ukrainian).
const PURCHASE_WORDS: &[&str] = &[
    // English
    "buy",
    "pay",
    "order",
    "checkout",
    "check out",
    "purchase",
    "subscribe",
    "donate",
    // German
    "kaufen",
    "bezahlen",
    "zahlen",
    "bestellen",
    "zahlungspflichtig",
    "bestellung aufgeben",
    "zur kasse",
    "kasse",
    "abonnieren",
    "spenden",
    // Spanish
    "comprar",
    "pagar",
    "pedir",
    "realizar pedido",
    "hacer pedido",
    "finalizar compra",
    "tramitar pedido",
    "suscribirse",
    "suscribirme",
    "donar",
    // French
    "acheter",
    "payer",
    "commander",
    "passer commande",
    "passer la commande",
    "valider la commande",
    "s'abonner",
    "je m'abonne",
    "faire un don",
    // Italian
    "acquista",
    "compra",
    "paga",
    "ordina",
    "effettua ordine",
    "effettua l'ordine",
    "procedi all'ordine",
    "vai alla cassa",
    "cassa",
    "abbonati",
    "dona",
    // Brazilian Portuguese (with the Spanish "comprar" and "pagar")
    "encomendar",
    "fazer pedido",
    "finalizar pedido",
    "fechar pedido",
    "assinar",
    "inscrever se",
    "doar",
    // Russian
    "купить",
    "оплатить",
    "заплатить",
    "заказать",
    "оформить заказ",
    "оформить подписку",
    "подписаться",
    "пожертвовать",
    // Turkish
    "satın al",
    "satin al",
    "öde",
    "ödeme yap",
    "sipariş ver",
    "siparişi tamamla",
    "siparişi onayla",
    "abone ol",
    "bağış yap",
    // Ukrainian
    "купити",
    "придбати",
    "оплатити",
    "сплатити",
    "замовити",
    "оформити замовлення",
    "оформити підписку",
    "підписатися",
    "пожертвувати",
];

/// The same for the languages without spaces between words, and Korean,
/// which joins endings to them: matched anywhere in the text.
const PURCHASE_PARTS: &[&str] = &[
    // Japanese
    "購入",
    "買う",
    "今すぐ買",
    "注文",
    "支払",
    "決済",
    "レジに進む",
    "定期購読",
    "寄付",
    // Korean
    "구매",
    "구입",
    "결제",
    "지불",
    "주문",
    "구독",
    "기부",
    "후원",
    // Chinese, simplified and traditional
    "购买",
    "購買",
    "支付",
    "付款",
    "下单",
    "下單",
    "订购",
    "訂購",
    "订单",
    "訂單",
    "结账",
    "結帳",
    "結賬",
    "结算",
    "結算",
    "抢购",
    "搶購",
    "订阅",
    "訂閱",
    "捐款",
    "捐赠",
    "捐贈",
];

fn takes_card(passage: &Passage) -> bool {
    match passage.role {
        Role::Field(FieldKind::Card) => true,
        Role::Field(_) | Role::Select => names_card(&passage.text),
        _ => false,
    }
}

/// Whether pressing `passage` buys or pays by its words.
fn buys(passage: &Passage) -> bool {
    names(&passage.text, PURCHASE_WORDS, PURCHASE_PARTS)
}

/// What `verb` on the passage `target` of `readout` counts as, on a page
/// that embeds `embedded`.
pub(crate) fn classify(readout: &Readout, embedded: Embedded, target: u16, verb: Verb) -> ActClass {
    let passages = &readout.passages;
    if embedded == Embedded::Payment || passages.iter().any(takes_card) {
        return ActClass::PaymentPage;
    }
    let presses = matches!(verb, Verb::Click | Verb::Submit | Verb::Open);
    let element = passages.iter().find(|passage| passage.id == target);
    if presses && element.is_some_and(buys) {
        return ActClass::Outward(Reason::Purchase);
    }
    let signs_in = passages.iter().any(|passage| {
        matches!(
            passage.role,
            Role::Field(FieldKind::Password | FieldKind::OneTimeCode)
        )
    });
    if signs_in {
        return ActClass::Outward(Reason::SignIn);
    }
    // The unread frame may hold the card form that the button pays with.
    let sells = |it: &Passage| it.role == Role::Button && buys(it);
    if embedded == Embedded::Unread && passages.iter().any(sells) {
        return ActClass::Outward(Reason::Purchase);
    }
    let only_button = || {
        let buttons = passages.iter().filter(|it| it.role == Role::Button).count();
        let fields = passages.iter().any(|it| matches!(it.role, Role::Field(_)));
        buttons == 1 && fields && element.is_some_and(|it| it.role == Role::Button)
    };
    if verb == Verb::Submit || (verb == Verb::Click && only_button()) {
        return ActClass::Outward(Reason::Submit);
    }
    ActClass::Plain
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINK: Role = Role::Link { same_site: true };

    fn page(passages: &[(Role, &str)]) -> Readout {
        Readout {
            epoch: 1,
            read: 1,
            title: None,
            passages: passages
                .iter()
                .zip(1u16..)
                .map(|((role, text), id)| Passage {
                    id,
                    role: *role,
                    text: (*text).to_owned(),
                    verbatim: true,
                    value: None,
                    region: 0,
                    href: None,
                })
                .collect(),
        }
    }

    fn click(role: Role, text: &str) -> ActClass {
        // Two more buttons, so no button is the only one.
        let readout = page(&[(role, text), (Role::Button, "Menu"), (Role::Button, "More")]);
        classify(&readout, Embedded::None, 1, Verb::Click)
    }

    #[test]
    fn a_login_form_is_a_sign_in() {
        for secret in [FieldKind::Password, FieldKind::OneTimeCode] {
            let readout = page(&[
                (Role::Field(FieldKind::Email), "Email"),
                (Role::Field(secret), "Secret"),
                (Role::Button, "Sign in"),
            ]);
            for (target, verb) in [(3, Verb::Click), (1, Verb::Fill), (1, Verb::Submit)] {
                assert_eq!(
                    classify(&readout, Embedded::None, target, verb),
                    ActClass::Outward(Reason::SignIn),
                    "{secret:?} {verb:?}"
                );
            }
        }
    }

    #[test]
    fn nothing_runs_on_a_payment_page() {
        for (role, name) in [
            (Role::Field(FieldKind::Card), ""),
            (Role::Field(FieldKind::Text), "Card number"),
            (Role::Field(FieldKind::Text), "Kartennummer *"),
            (Role::Field(FieldKind::Number), "CVC"),
            (Role::Field(FieldKind::Text), "カード番号"),
        ] {
            let readout = page(&[
                (role, name),
                (LINK, "Help"),
                (Role::Button, "Place order"),
                (Role::Field(FieldKind::Password), "Password"),
            ]);
            for (target, verb) in [
                (1, Verb::Fill),
                (2, Verb::Click),
                (3, Verb::Click),
                (99, Verb::Click),
            ] {
                assert_eq!(
                    classify(&readout, Embedded::None, target, verb),
                    ActClass::PaymentPage,
                    "{name} {verb:?}"
                );
            }
        }
        // Text about cards takes none.
        assert_eq!(click(LINK, "Where is my card number?"), ActClass::Plain);
    }

    #[test]
    fn a_provider_frame_makes_a_payment_page() {
        let readout = page(&[(LINK, "Help"), (Role::Button, "Continue")]);
        for (target, verb) in [(1, Verb::Click), (2, Verb::Click), (99, Verb::Fill)] {
            assert_eq!(
                classify(&readout, Embedded::Payment, target, verb),
                ActClass::PaymentPage
            );
        }
    }

    #[test]
    fn an_unread_frame_asks_only_beside_a_purchase_button() {
        let steps = [(1, Verb::Click), (2, Verb::Click), (3, Verb::Fill)];
        let with = |role, text| {
            page(&[
                (LINK, "Help"),
                (Role::Button, "Show more"),
                (Role::Field(FieldKind::Text), "Name"),
                (role, text),
                // The only button of a page with a field would count as submit.
                (Role::Button, "Close"),
            ])
        };
        let shop = with(Role::Button, "Pay now");
        // A map or a video on a page that sells nothing, or only links to a shop.
        let plain = [with(Role::Button, "Menu"), with(LINK, "Checkout")];
        for (target, verb) in steps {
            assert_eq!(
                classify(&shop, Embedded::Unread, target, verb),
                ActClass::Outward(Reason::Purchase)
            );
            assert_eq!(
                classify(&shop, Embedded::None, target, verb),
                ActClass::Plain
            );
            for page in &plain {
                assert_eq!(
                    classify(page, Embedded::Unread, target, verb),
                    ActClass::Plain
                );
            }
        }
    }

    #[test]
    fn buying_words_are_a_purchase_in_every_language() {
        for text in [
            "Place order",
            "BUY NOW",
            "Checkout (2)",
            "B\u{200b}uy",
            "Jetzt kaufen",
            "Comprar ahora",
            "Passer la commande",
            "S\u{2019}abonner",
            "Acquista ora",
            "今すぐ購入",
            "결제하기",
            "Finalizar pedido",
            "Оформить заказ",
            "SİPARİŞ VER",
            "Оформити замовлення",
            "立即购买",
            "提交訂單",
        ] {
            assert_eq!(
                click(Role::Button, text),
                ActClass::Outward(Reason::Purchase),
                "{text}"
            );
        }
        // Whole words only.
        assert_eq!(click(Role::Button, "Border colour"), ActClass::Plain);
        assert_eq!(click(Role::Button, "Repay"), ActClass::Plain);
    }

    #[test]
    fn a_submit_asks() {
        let search = page(&[
            (Role::Field(FieldKind::Search), "Search"),
            (Role::Button, "Go"),
        ]);
        let submit = ActClass::Outward(Reason::Submit);
        assert_eq!(classify(&search, Embedded::None, 1, Verb::Submit), submit);
        assert_eq!(classify(&search, Embedded::None, 2, Verb::Click), submit);
        assert_eq!(
            classify(&search, Embedded::None, 1, Verb::Fill),
            ActClass::Plain
        );
    }

    #[test]
    fn a_key_passes_the_same_checks_as_a_click() {
        let signs_in = page(&[
            (Role::Field(FieldKind::Email), "Email"),
            (Role::Field(FieldKind::Password), "Password"),
        ]);
        let pays = page(&[(Role::Field(FieldKind::Card), ""), (Role::Slider, "Tip")]);
        let form = page(&[
            (Role::Field(FieldKind::Text), "Name"),
            (Role::Slider, "Volume"),
            (Role::Button, "Save"),
        ]);
        for (readout, target, expected) in [
            (&signs_in, 1, ActClass::Outward(Reason::SignIn)),
            (&pays, 2, ActClass::PaymentPage),
            (&form, 2, ActClass::Plain),
        ] {
            // A number set in a slider counts as the key that moves it.
            for verb in [Verb::Press, Verb::Fill] {
                assert_eq!(classify(readout, Embedded::None, target, verb), expected);
            }
        }
        // Return is a submit, never a plain key.
        assert_eq!(
            classify(&form, Embedded::None, 1, Verb::Submit),
            ActClass::Outward(Reason::Submit)
        );
    }

    #[test]
    fn a_plain_link_or_button_is_plain() {
        assert_eq!(click(LINK, "Opening hours"), ActClass::Plain);
        assert_eq!(click(Role::Button, "Show more"), ActClass::Plain);
        let lone = page(&[(Role::Button, "Show more")]);
        assert_eq!(
            classify(&lone, Embedded::None, 1, Verb::Click),
            ActClass::Plain
        );
    }
}
