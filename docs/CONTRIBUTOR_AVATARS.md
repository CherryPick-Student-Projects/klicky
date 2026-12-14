# Contributor-avatar automation

Contributors only maintain their row in [CONTRIBUTORS.md](../CONTRIBUTORS.md). Once maintainers complete the setup below, a dedicated private GitHub App synchronizes the generated portrait sections in README.md and packaging/apt/index.html. There are no follow-up synchronization PRs.

## Contributor registration

The existing required Contributor avatar policy check also checks the PR author's GitHub profile against the proposed contributor table, case-insensitively. GitHub Bot accounts and PRs with the maintainer-applied `contributor-credit-exempt` label are exempt. Create this label when an exception is needed. A separate trusted reminder workflow uses only read access to contents and PR-comment write access, never checks out PR code, and posts at most one reminder per PR. No App permissions or branch rules change. The required PR check reads the profile parser from the trusted base commit and the proposed credits from the merge commit. The PR workflow definition itself remains editable by PR authors: maintainers must review changes to workflows and validation scripts before merging. This is a contribution-policy gate, not a tamper-proof security boundary; enforcing immutable workflow definitions requires separate repository protection.

## Workflow and security boundaries

- The uniquely named **Contributor avatar policy** check runs on every PR, including unrelated changes, so making it required cannot leave skipped-path PRs blocked. Read-only PR checks accept unchanged avatar sections, including credit-only PRs while an earlier synchronization is pending. They also accept exact canonical generation, but reject other edits inside the generated sections. Normal README or website prose changes remain allowed.
- The privileged job runs only on a push to `Muneer320/klicky:master` or a manual dispatch selecting `master`. It checks out current master, never a PR head. PR tests have no App token or protected environment.
- The App token is restricted to this installation, repository and Contents write permission. It is revoked at job completion. Its own push events skip the synchronization job using the configured bot login, which is checked against the token action's App slug.
- Before pushing, the workflow verifies the actual repair commit against its fetched base: only the two output files may change, their contents must equal canonical rendering of the base, the checkout must be clean, and file-mode changes, renames and new/deleted files are rejected. This preserves everything outside the generated sections. Normal fast-forward pushes, serialization, bounded regeneration after races and no-op detection remain in place.
- App pushes trigger ordinary CI and website publication. The website renders from canonical credits before publishing, including when a deployment races the repair. Its existing stable-release gate remains unchanged: newer unreleased source waits for an eligible deployment.

**GitHub-enforced:** private installation scope, repository permissions, protected-environment branch access, and branch/ruleset enforcement. **Workflow-enforced:** event guards, bot-recursion guard, generated-section/file restrictions and retry/no-op behavior. Contents write is repository-wide; GitHub does not restrict this credential to two files or HTML regions. Review changes to this workflow and generator accordingly. The bypass grants no additional API permissions. No Pull requests, Workflows, Actions or Administration permission is requested; Contents write still permits repository-wide content operations, not just portrait changes.

## One-time setup

These account, credential and protection changes require maintainer approval. They are not performed by merging the workflow. Do not reuse the club-sync App or a personal access token.

### 1. Register and install the private App

Open [personal developer settings: GitHub Apps](https://github.com/settings/apps), then **New GitHub App**.

- Name: a unique name such as `Klicky Contributor Avatars`.
- Homepage: `https://github.com/Muneer320/klicky`.
- Disable webhooks; leave callback/setup URLs and user authorization features unused. Do not generate a client secret.
- Repository permissions: **Contents: Read and write**; **Metadata: Read-only** is required by GitHub. Every other repository, organization and account permission stays **No access**.
- **Where can this GitHub App be installed? Only on this account.**
- After approval, generate one private key. Store its PEM securely and never paste it into issues, PRs or logs.
- Under **Install App**, install on **Muneer320**, choosing **Only select repositories: klicky**. No other installation or repository should be present.
- Record the App's **Client ID**, numeric **App ID**, and slug. The bot login is `SLUG[bot]`; its public identity can be checked with `gh api 'users/SLUG[bot]' --jq .login`.

### 2. Restrict credential access to master

At [repository environments](https://github.com/Muneer320/klicky/settings/environments), create an environment named **contributor-avatars**.

- Under **Deployment branches and tags**, select **Selected branches and tags**, then add a **Branch** rule for exactly `master`. Do not allow tags or use an all-branches/protected-branches wildcard.
- Leave required reviewers and wait timers unset so approved master events run automatically.
- Add the environment secret **KLICKY_AVATAR_APP_PRIVATE_KEY**, containing the PEM from this App only. Do not create a duplicate repository-level secret.

At [Actions variables](https://github.com/Muneer320/klicky/settings/variables/actions), add these repository variables:

| Variable | Exact value |
|---|---|
| `KLICKY_AVATAR_APP_CLIENT_ID` | This App's Client ID, not its numeric App ID |
| `KLICKY_AVATAR_BOT_LOGIN` | This App's exact `SLUG[bot]` login |

The numeric App ID is used to identify the ruleset bypass actor; it is not a workflow secret. No broad token, Actions write or PR write permission is needed.

### 3. Move only the blocking requirements into a ruleset

Inspected on 13 December 2026: master has classic protection and no repository rulesets. It requires a PR, zero approving reviews, resolved conversations, strict status checks, linear history, and prohibits force pushes and deletion. Classic administrator enforcement is currently off.

Rulesets and classic protection are additive. A ruleset bypass cannot override the same requirement left in classic protection. Use this order, preserving enforcement throughout:

1. Save a read-only snapshot with `gh api repos/Muneer320/klicky/branches/master/protection` and `gh api repos/Muneer320/klicky/rulesets`. Recheck settings for changes since this guide was written.
2. At [repository rulesets](https://github.com/Muneer320/klicky/settings/rules), create a **branch ruleset** named **Klicky master PR and checks**, enforcement **Active**, targeting exactly `refs/heads/master`.
3. Set **Require a pull request before merging**: approving reviews **0**; stale-review dismissal, code-owner review and last-push approval **off**; require conversation resolution **on**.
4. Set **Require status checks to pass**, with **Require branches to be up to date** enabled. Retain the existing five checks and add **Contributor avatar policy**, as listed below, retaining their **GitHub Actions** expected source (integration ID `15368`).
5. **Add bypass**: select only the newly installed avatar App, using its numeric App ID to distinguish it. Bypass mode must be **Always allow**, not **For pull requests only**. Do not add repository roles, teams, users or other Apps. Put only PR/status-check requirements in this bypassable ruleset.
6. Save and read back the active ruleset before editing classic protection. Confirm the exact master target, all six strict checks and only this App in its bypass list.
7. Edit the existing [classic branch protection](https://github.com/Muneer320/klicky/settings/branches). Remove only **Require a pull request before merging** and **Require status checks to pass before merging**, now enforced by the active ruleset. Keep conversation resolution, linear history, force-push prohibition, deletion prohibition and all other existing settings intact. Do not delete the classic rule or add a broad bypass.
8. Read back both policies. Non-App actors must still face PR/status requirements; the App bypasses only those two requirements and remains subject to the retained integrity rules. Administrators will also face the new PR/status rules, strengthening the prior administrator exemption rather than adding an unrelated bypass.

| Required check | Expected source |
|---|---|
| `ubuntu-latest` | GitHub Actions (`15368`) |
| `macos-latest` | GitHub Actions (`15368`) |
| `debian-package` | GitHub Actions (`15368`) |
| `arch-package` | GitHub Actions (`15368`) |
| `apt-repository` | GitHub Actions (`15368`) |
| `Contributor avatar policy` | GitHub Actions (`15368`) |

If another organization rule, classic requirement, environment policy or App permission still blocks a push, the job fails with the push diagnostic. Inspect that restriction; do not disable protection, force-push or expand App permissions to make it green.

### 4. Verify once, then leave contributors out of the loop

After the reviewed workflow is merged and the approved setup is complete, dispatch **Contributor avatars** on **master**. A synchronized roster should produce no commit. The next real credit-only merge should produce one App-authored fast-forward repair containing only the two generated regions, then skip privileged synchronization on its own push. Confirm ordinary CI, the eligible website deployment, and rejection of a noncanonical manual avatar edit in a disposable PR fixture.

Keep live App-token minting, protected-branch push and website publication marked unverified until observed. Do not manufacture public contributor entries or weaken protections just to exercise the write path.

## Focused local checks and recovery

```sh
python3 -B -m unittest discover -s scripts -p test_contributor_avatars.py
python3 -B scripts/sync-contributor-avatars.py --check
python3 -B scripts/check-docs.py
```

For a PR fixture, fetch its base commit and run `python3 -B scripts/sync-contributor-avatars.py --check-pr BASE_SHA`. Credit-only changes pass even before generation; noncanonical portrait edits fail. For a repair fixture, run the generator, commit only the two output files, then run `python3 -B scripts/sync-contributor-avatars.py --verify-generated BASE_SHA` before pushing. The base must be its full 40-character commit SHA.

If synchronization is interrupted, rerun the workflow on master after correcting the actual configuration error. Each attempt fetches fresh master and regenerates; it does not reuse a stale branch or overwrite remote history. Maintainers can run the generator locally for diagnosis, but contributors never need to regenerate portraits.

References: [GitHub App permissions](https://docs.github.com/en/apps/creating-github-apps/registering-a-github-app/choosing-permissions-for-a-github-app), [token action](https://github.com/actions/create-github-app-token), [ruleset layering](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-rulesets/about-rulesets#about-rule-layering), [ruleset creation](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-rulesets/creating-rulesets-for-a-repository).
