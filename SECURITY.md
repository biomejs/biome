# Security Policy

## Supported versions

Security fixes are released in the latest stable version of `@biomejs/biome`. Check that you can reproduce the issue with that version before you report it.

## Reporting a vulnerability

Report vulnerabilities privately through [GitHub Security Advisories](https://github.com/biomejs/biome/security/advisories/new). Don't open a public issue, discussion, or pull request for them.

**Reports must come from real-world cases.** Show how the problem affects someone in realistic use of Biome. We don't accept reports that are based only on analysis of the codebase.

Include:

- the output of `biome rage`, after you check it for information that you don't want to share;
- the smallest configuration, source files, and command that reproduce the issue;
- who the attacker is, what they control, and what they gain that they couldn't already do.

If you used AI assistance, say so, and reproduce the issue yourself before you submit it.

Biome is maintained by volunteers, so we can't commit to a response time.

## Threat model

Biome is a developer tool that runs with the permissions of the user who invokes it. **Biome trusts the project it runs on, including its configuration files, plugins, and dependencies.** If you don't trust a project, run Biome on it in a sandbox, without access to secrets.

For example, `biome migrate` uses Node.js to load the configuration of other tools, such as ESLint, Prettier, and Stylelint. This executes JavaScript configuration files, and the shared configurations and plugins they reference, by design.

## Out of scope

We don't treat the following as vulnerabilities:

- Code execution, file reads, or file writes that require control over the project's configuration, plugins, dependencies, or symbolic links.
- Crashes, hangs, or excessive memory use caused by a source file or configuration file.
- Lint rules that miss a problem, including rules in the `security` group. Lint rules help find mistakes, and they aren't a security boundary.
- Antivirus detections without evidence that a published artifact was tampered with.

If you think that one of these is a bug, report it in a [public issue](https://github.com/biomejs/biome/issues/new/choose).

## In scope

Examples of reports that we want to receive privately:

- A compromised release artifact, npm package, or crate published by Biome.
- A weakness in this repository's GitHub Actions workflows that exposes secrets or write access to untrusted contributors.
- A way for someone who doesn't control the project, such as a remote website, to execute code or access files through Biome.
