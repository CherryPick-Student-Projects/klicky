# Pull request

## Problem

Describe the problem this change solves.

## Approach

Explain the implementation and important tradeoffs.

## Related issues

<!-- Link the original issue URL and any related pull requests.
Use "Related to" for work that is not complete upstream yet. -->

## Verification

List the commands and hardware checks you ran.

```text
cargo fmt --check
cargo check --all-targets
cargo test
cargo clippy --all-targets --all-features -- -D warnings
cargo build --release
```

## UI evidence (when applicable)

<!-- For app or website UI changes, embed screenshots or a short recording here,
not only in a comment. Show the changed appearance, interaction or state; include
before/after views where useful and name the platform/desktop. Keep private
desktop content out of the capture and label mockups/previews clearly.
For changes without UI impact, this section may be omitted. -->

## Checklist

- [ ] The change is focused and contains no unrelated cleanup.
- [ ] Formatting, check, tests, Clippy, and release build pass.
- [ ] New behavior has focused tests where useful.
- [ ] User-visible behavior is documented.
- [ ] UI changes include screenshots or a short recording in the description (not applicable to changes without UI impact).
- [ ] Input or audio claims include real platform evidence.
- [ ] No secrets, local paths, generated output, or private configuration are committed.
- [ ] Public documentation contains no em dashes.
- [ ] Sound assets include redistribution permission.
