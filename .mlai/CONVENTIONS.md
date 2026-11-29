# Conventions

## Guards (added after a mistake repeated)
- A check that ran zero tests is not a passing check; make sure the runner collects the tests.
- Report a test, build or fix as passing only after running it in the same task; quote the command and its result, and write "Not verified:" otherwise.
- Before calling UI work done, render it in the browser at 390px and 1280px and check overflow, clipped text, overlap and contrast.
