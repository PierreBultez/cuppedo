# Local Manual Test Walkthroughs

Every sprint PR — and every follow-up fix pushed to a sprint PR — ships a **step-by-step local test
walkthrough** so the repository owner can verify the delivery by hand before the squash-merge
(see `AGENTS.md §5` and `docs/05-roadmap-and-sprints.md §7.2`).

## Rules

- One file per sprint / block: `docs/manual-testing/sprint-<n>.md` (e.g. `sprint-2.md`, `p1.2.md`).
- The **same walkthrough** is pasted into the PR description under `## How to test locally`.
  When a fix commit changes behavior, update both the file and the PR description, and add a
  `Retest after fix` subsection listing only the scenarios impacted by that fix.
- Every command must have been **executed by the author** on a disposable database before being
  published (no untested commands).
- Use a disposable database (`cuppedo_manual`) so the owner's working `cuppedo` database is never
  wiped, and ports that do not collide with other local projects (API `8090`, storefront `4200`).
- Each scenario states **steps** and the **expected result**; scenarios needing a browser say so.
- Structure:
  1. Prerequisites & automated gate (`./scripts/check-all.sh`)
  2. Disposable environment setup (database, migrations, fixtures, accounts, builds)
  3. Start services
  4. Scenarios (one per deliverable / fixed finding), ending with destructive ones (rate limiting…)
  5. Cleanup
