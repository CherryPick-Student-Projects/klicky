# Pull request

## Problem

Describe the problem this change solves.

## Approach

Explain the implementation and important tradeoffs.

## Related issues

<!-- Link the issue used to coordinate this change and any related pull requests.
Use "Related to" for work that is not complete upstream yet. -->

## Verification

List the applicable commands, verification journeys, platforms and results.
Explain any checks that were blocked, skipped or did not apply. Use the
[verification guide](https://github.com/Muneer320/klicky/blob/master/AGENTS.md#verify-the-changed-behavior-then-stop) to select local
checks for the affected component, including the separate manifest for Linux
tray changes. Describe any remaining native desktop or physical hardware checks.
Required CI still applies.

## UI evidence (when applicable)

<!-- For app or website UI changes, embed screenshots or a short recording here,
not only in a comment. Show the changed appearance, interaction or state; include
before/after views where useful and name the platform/desktop. Keep private
desktop content out of the capture and label mockups/previews clearly.
For changes without UI impact, this section may be omitted. -->

## Checklist

- [ ] The change is focused and contains no unrelated cleanup.
- [ ] Applicable local checks and their results are documented above.
- [ ] New behavior has focused tests where useful.
- [ ] User-visible behavior is documented.
- [ ] UI changes include screenshots or a short recording in the description (not applicable to changes without UI impact).
- [ ] Input or audio claims include real platform evidence.
- [ ] No secrets, local paths, generated output, or private configuration are committed.
- [ ] Public documentation contains no em dashes.
- [ ] Sound assets include redistribution permission.
