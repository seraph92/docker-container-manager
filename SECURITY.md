# Reporting a security issue

Use [GitHub private vulnerability reporting](https://github.com/seraph92/docker-container-manager/security/advisories/new) when available. If the form is unavailable, open an issue titled “Private security contact requested” without technical details so the maintainer can arrange a private channel.

In a private report, include the affected version or commit, operating system, Docker version, expected behavior, observed behavior, and a minimal example with synthetic data. Remove credentials, hostnames, local paths, and personal information. Avoid uploading raw logs, Compose files, or inspect output.

## Safe use

- Run dcm only against trusted Docker daemons and projects. Verify the selected Docker context and socket before changing a project.
- Environment masking matches key names in the Info tab. Custom patterns replace the defaults. Inspect screenshots before sharing them.
- Logs, process arguments, labels, YAML, and command output can contain secrets. Restrict access to exports and debug logs, including existing files selected with `--log-file`.
