<!-- dossier-format: 1 -->
# LES-014 · Worker branches arrive with tests that never ran

- kind: lesson
- status: approved
- created: 2026-12-11T11:56:33+01:00
- author: reynan
- via: reynan-claude
- confidence: experience
- topic: process
- approved: 2026-12-26T09:25:56+01:00 by reynan
- valid-from: 2026-12-26T09:25:56+01:00
- history: 2026-12-11T11:56:33+01:00 reynan via reynan-claude: created
- history: 2026-12-26T09:25:56+01:00 reynan via reynan-claude: approved

## Statement

Worker tests can be wrong on arrival because workers do not run them: in batch15 the integration pass found a wrong selector (T-736), unawaited lazy UI (T-742, T-750), missing mocks (T-678, T-741), tests not updated for another task's change (T-737, T-738) and two bundle budgets over. Plan the final test pass to include fixing worker tests and the frame build.

## Valid for

Batches where worker agents write code and tests but the integrator runs the tests once at the end (DEC-068)

## Evidence

fix/batch15 integration test pass, commits 9abe8c6d8 and 7fd19cd68
