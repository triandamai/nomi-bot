# Strict TDD & Zero Test Bypass (Critical)

Every bug fix, behavior change, and new feature must follow strict Test-Driven Development (**Red → Green → Refactor**), and existing tests are protected contracts that must never be bypassed to make a change pass.

## 1. Mandatory Red → Green → Refactor Workflow
1. **Red:** Write or update a failing automated test covering the exact bug, regression, or new requirement *before* editing implementation code.
2. **Verify the failure:** Run the test and confirm it fails for the expected reason.
3. **Green:** Implement the minimal change required to make the new test and all existing tests pass without breaking any existing contract.
4. **Refactor & verify:** Clean up while keeping all targeted suites green after the final edit.

## 2. Forbidden Test Bypasses
Never modify tests to hide a regression or force a build green:
- Never delete, comment out, or disable a failing test or assertion.
- Never skip a test (`it.skip`, `test.skip`, `describe.skip`, `xit`, `#[ignore]`, `--skip`).
- Never loosen thresholds, broaden matchers, or rewrite an existing assertion just to match broken or stripped-down output.
- Never relax lint, typecheck, or CI policy gates to let a change through.

## 3. Required Engineering Workaround
When a new requirement causes an existing test to fail:
- Treat the failing test as a protected product, design, or API contract.
- Design a proper workaround or solution that satisfies **both** the new requirement and every existing test.

## 4. Only Allowed Exception
An existing test's contract may only be changed when the user **explicitly** asks to change or remove that exact behavior. Even then, update the test first under Red → Green → Refactor.

## 5. Verification Honesty
Never report a test, lint check, or build as passing unless you ran it after your final edit and observed all reported cases pass without skipped or relaxed assertions.
