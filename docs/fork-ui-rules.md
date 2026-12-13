# Fork UI rules: a stable frame

Owner: fork `reynanTandoyo/Zephium`. These rules come from the person who uses
this fork (DEC-022) and bind every agent and person who changes `frame/`. They
add to [frontend.md](frontend.md); they do not replace it. Read both before
changing a panel, view, page, mode or toolbar.

## The rule

**When something changes on screen, the container and its background stay
where they are. Only what is inside changes.**

- Switching a panel, view, page, mode, tab, dialog or step keeps one constant
  container and background. The old content leaves and the new content arrives
  *inside* it (fade, swap, slide of the content). The container itself must not
  move, resize, jump, jiggle or slide.
- A control or message that appears and disappears (a button, a banner, a
  status line, a badge, an error) must not push or pull its neighbours. Give it
  a reserved slot that is always there, put it in a layer above the content, or
  swap it with another element of the same size. Never insert it as an extra
  row or column that shifts the rows after it.
- Do not animate `height`, `width`, `top`, `left`, `margin` or `padding` of a
  container that has siblings. Animate `transform` and `opacity` of the content
  inside it, with the shared motion tokens (`--motion-*`, `shared/lib/motion.ts`)
  and a reduced-motion path.
- The first frame after a click shows the final geometry. Loading states take
  the same size as the loaded content (skeleton, fixed height, min size), so
  nothing moves when the data arrives.
- Scrollbars, tooltips, popups and focus rings must not change the size of the
  thing they belong to.

## Window buttons never overlap anything

The Windows minimise, maximise and close buttons sit over the top right corner
of the window in **every** view, not only the browser view. Every full-window
page, dialog page and panel (Settings, Mail, Calendar, Work, About, onboarding,
downloads, any page added later) must reserve that corner (the shared
`captionReserve` in `frame/src/shared/lib/caption.ts`, T-194) so no control,
title, toolbar button or text sits under the buttons. A new view is not done
until a test asserts that nothing in it intersects the caption area, and the
person has not had to ask (DEC-023).

## Settings only show what is switched on

The settings navigation follows the feature switches (**Settings > Features**,
listed right after Profiles, which leads the list since T-823). A feature that
is switched off has no group, page or entry in the navigation and no result in
settings search; switching it on brings them back at once. Settings are grouped
by what they configure (Browser, AI, Work, Mail, Calendar, Tools, App), not by
where they were added (DEC-023).

## Notices over the list, not before it

Anything that belongs to the page and is not part of the column's permanent
layout (a permission question, the hiding picker, the split prompt, a page
request such as a sign-in or a blocked pop-up) is drawn in a zero-height layer
(`.notice-layer` in `Shell.svelte`, `.request-layer` in `AddressField.svelte`)
over the top of what follows. The layer has a surface background and a shadow
and is hidden while empty. The tab list never moves (T-217). A new notice joins
one of these layers; do not add a row to the column.

## Deliberate layout animation (T-218)

Three places still animate a layout property. Each was checked and is kept:

- **`.browser-sidebar[data-reshaping]` animates `width`.** The column's width
  *is* the shape change between the full sidebar and the rail, and the native
  page morph reads that width every frame to place the page. What the column
  holds keeps its final width (`.sidebar-columns`), so only the space beside it
  moves. Replacing it by a transform would leave the native page and the
  column out of step. Keep, and keep it on `--motion-page`.
- **Onboarding `Window.svelte` animates `grid-template-columns`.** It is an
  illustration of that same morph inside the setup story, not a control: the
  mock window has no neighbours that a user works with, and nothing in it is
  measured by native code. Keep.
- **`TabRow` `.tab-label`** no longer animates `margin-inline-end`. The label
  keeps its width and the end of the title fades earlier when the close control
  shows (`--label-reserve`, an animated registered length used by the mask).

## How to check it

- Component tests run in real Chromium, so `getBoundingClientRect()` is real:
  assert that the container and its siblings have the same rectangles before,
  during (after the first frame) and after the change. A test that only checks
  text is not enough for a layout change.
- Look at the change at the app's smallest supported width and with a long
  label, a long locale (German, Russian) and RTL.
- Say in the task note what you measured. Name what needs a native run.

## Known places to keep right

- The sidebar column: the address field, the extension store button ("Remove
  from Zephium") and the tab list must not move when the button appears
  (T-212).
- Mode switches (Browse, Work, Mail, Calendar): the shell frame stays, the page
  inside changes.
- Settings, Mail and Calendar side panels, onboarding steps.

When you find another place that breaks the rule, add a task with `todo add`
and do not leave it silent.
