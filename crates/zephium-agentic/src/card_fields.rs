//! Which field names ask for a payment card, in the shipped languages. Fork
//! only (T-1178): one closed list for the snapshot decoder, which sees a
//! secret field's name before it is redacted, and for the tools of outside
//! AI apps.

/// Names of payment card fields, as whole words.
const CARD_WORDS: &[&str] = &[
    "card number",
    "credit card number",
    "debit card number",
    "cardnumber",
    "name on card",
    "cardholder",
    "cc number",
    "cvv",
    "cvv2",
    "cvc",
    "cvc2",
    "csc",
    "kartennummer",
    "kreditkartennummer",
    "karteninhaber",
    "kartenprüfnummer",
    "número de tarjeta",
    "número de la tarjeta",
    "titular de la tarjeta",
    "numéro de carte",
    "numéro de la carte",
    "titulaire de la carte",
    "cryptogramme",
    "numero carta",
    "numero di carta",
    "numero della carta",
    "titolare della carta",
    "número do cartão",
    "número de cartão",
    "nome no cartão",
    "titular do cartão",
    "номер карты",
    "номер картки",
    "kart numarası",
    "kart üzerindeki isim",
];

const CARD_PARTS: &[&str] = &[
    "カード番号",
    "カード名義",
    "카드번호",
    "卡号",
    "卡號",
    "持卡人",
];

/// Lower case, one space around every word, and none of the invisible marks a
/// page can hide inside a word.
fn words(text: &str) -> String {
    let plain: String = text
        .to_lowercase()
        .chars()
        .filter(|ch| {
            // U+0307 is what lower-casing leaves of the Turkish capital I.
            !matches!(
                ch,
                '\u{ad}' | '\u{307}' | '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}'
            )
        })
        .collect();
    let mut out = String::from(" ");
    for word in plain
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|word| !word.is_empty())
    {
        out.push_str(word);
        out.push(' ');
    }
    out
}

/// Whether `text` holds one of `whole` as whole words, or one of `parts`
/// anywhere.
pub fn names_any(text: &str, whole: &[&str], parts: &[&str]) -> bool {
    let spaced = words(text);
    if whole.iter().any(|phrase| spaced.contains(&words(phrase))) {
        return true;
    }
    let joined = spaced.replace(' ', "");
    parts.iter().any(|part| joined.contains(part))
}

/// Whether a field of this name takes a payment card.
pub fn names_payment_card(name: &str) -> bool {
    names_any(name, CARD_WORDS, CARD_PARTS)
}
