# Pull request

## Summary and motivation

Explain the problem, the change and why it is needed.

## Related issues and ownership

- Issue:
- Assignment confirmed:
- Related work or dependencies:

Use `Closes #NUMBER` only when the PR completes the issue scope.
Otherwise use `Related to #NUMBER`.

Follow the [assignment and implementation ownership policy](https://github.com/Muneer320/klicky/blob/master/CONTRIBUTING.md#assignment-and-implementation-ownership).

## Approach and tradeoffs

Describe important implementation choices and alternatives.
For a small documentation fix, a short explanation is sufficient.

## Affected components

List affected components, platforms and public interfaces.
State N/A when a category is not relevant.

## Verification environment

For substantive changes, record:

- Tested commit/revision:
- OS and architecture:
- Toolchain versions:
- Installation or build method:
- Relevant hardware or desktop:
- Commands or user journeys:

For small prose-only changes, record the relevant documentation checks.

## Verification results

| Verification type | Check or journey | Result | Evidence or limitation |
|---|---|---|---|
| Local automated checks | | Pass / Fail / Not run / N/A | |
| Hosted CI | | Pass / Fail / Pending / N/A | |
| Native desktop runtime | | Pass / Fail / Blocked / N/A | |
| Physical hardware | | Pass / Fail / Blocked / N/A | |
| Live deployment or package | | Pass / Fail / Blocked / N/A | |

Include exact relevant commands and results. State failures, skipped
checks, blocked checks and untested platforms explicitly.

Use [AGENTS.md](https://github.com/Muneer320/klicky/blob/master/AGENTS.md) and the
[verification skill](https://github.com/Muneer320/klicky/blob/master/.agents/skills/verify-klicky/SKILL.md)
to choose appropriate checks. Linux tray and Windows qualification
have separate manifests and verification requirements.

Compilation does not prove native runtime behavior. Internal dispatch
timings do not establish acoustic latency. Refresh verification evidence
when later changes invalidate previous results. Required CI and human
review rules remain in effect.

## Documentation impact

For each relevant category, link the updated documentation or state
N/A with a short reason:

- [ ] CLI flags, commands or output:
- [ ] Config, schema or IPC:
- [ ] Installation, upgrade, removal or recovery:
- [ ] Supported platform and desktop behavior:
- [ ] UI or website:
- [ ] Sound-pack format:
- [ ] Troubleshooting:
- [ ] Release notes or Unreleased changelog:

Update affected documentation in the same behavior-changing PR where
practical. Verify instructions against the tested revision.

Distinguish stable releases, merged-but-unreleased changes,
source-only behavior and proposals. Do not advertise unavailable
distribution channels.

An internal-only refactor may mark documentation categories N/A.
A docs-only PR does not require unrelated Cargo builds.

## Compatibility, lifecycle and risks

Where applicable, describe CLI, IPC and configuration compatibility;
installation, upgrade, removal and recovery; settings and startup
preservation; Pause behavior; privacy, security and failure paths.

For unrelated categories, state N/A.

## UI evidence (when applicable)

Embed screenshots or a short recording in this PR description.
Identify the platform or desktop, show before/after evidence when
useful, label mockups clearly and redact private desktop content.

For changes without a UI impact, state N/A.

## Remaining limitations

Document unresolved issues, unverified platforms, pending checks
and known risks. Do not describe unperformed checks as passing.

## Contributor and AI disclosure

Describe any AI assistance in accordance with the existing
[contributor policy](https://github.com/Muneer320/klicky/discussions/359).

Human contributors must personally review and write their initial
PR descriptions. Assistance does not replace contributor understanding,
authorization, human review or authorship requirements.

## Checklist

Mark applicable items complete. Use N/A with a short explanation
for conditional items that do not apply.

- [ ] The issue, assignment and related work were checked.
- [ ] The change is focused and contains no unrelated cleanup.
- [ ] I understand and have personally reviewed the proposed changes.
- [ ] New or changed behavior has focused regression tests where useful, and relevant test results are documented honestly.
- [ ] Failures, blocked checks and untested platforms are disclosed.
- [ ] Applicable documentation and Unreleased changelog are updated.
- [ ] Relevant documentation-impact categories are addressed or N/A.
- [ ] UI evidence is embedded when applicable.
- [ ] Native input/audio claims have appropriate platform evidence.
- [ ] CLI, IPC, config and lifecycle compatibility was considered where relevant.
- [ ] No credentials, typed text, private paths, generated build output, private configuration or other sensitive data are committed or exposed.
- [ ] Sound assets have appropriate redistribution rights and provenance.
- [ ] Public documentation follows the project style without em dashes.
- [ ] Contributor credit is maintained in CONTRIBUTORS.md only.
- [ ] AI assistance is disclosed under the existing policy.
- [ ] Required CI and maintainer review remain in effect.
