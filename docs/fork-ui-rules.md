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
listed first). A feature that is switched off has no group, page or entry in
the navigation and no result in settings search; switching it on brings them
back at once. Settings are grouped by what they configure (Browser, AI, Work,
Mail, Calendar, Tools, App), not by where they were added (DEC-023).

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
