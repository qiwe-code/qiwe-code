# Contribute to QIWE Code

You can contribute a bug fix, a feature, or a documentation update. Open an
[issue](https://github.com/qiwe-code/qiwe-code/issues) to report a bug or propose a larger change.
You can open a pull request directly for a clear, small change.

## Prepare your change

1. Fork the repository if you do not have write access. Create a branch from `main`.
2. Follow [AGENTS.md](AGENTS.md) and its linked project rules. Keep the change focused.
3. Add a regression test for a bug fix or a test for changed behavior. Update the affected guide.
4. Update the English, Russian, and Spanish catalogs when you change interface text.
5. Add an unreleased item when the [release-note rules](docs/rules/release-notes.md) require it.

## Required checks

Install the tools listed in the [README](README.md#requirements). Run these commands from the editor
checkout before committing:

```sh
make check
make build
```

Run the application locally to verify interface changes. Report which platforms you checked. The
[local platform matrix](docs/ci.md#local-checks-before-committing) is available on Apple Silicon.
Repository checks cover the supported platforms when the change reaches `main`.

## Open a pull request

Push your branch and open a pull request against `main`. Explain the problem, the change, and the
checks you ran. Link the issue if one exists. A screenshot or short recording can help reviewers
check a visible change. A draft pull request can help you get feedback before the change is ready.

Use the [website repository](https://github.com/qiwe-code/qiwe-code-website) for website changes.
Use the [package author guide](docs/package-store.md) to publish modules, themes, or language
support.
