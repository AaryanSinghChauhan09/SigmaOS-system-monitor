# Changelog

## Unreleased

### Added

- initial SigmaOS-system-monitor (2026-12-11, `4e92a69`)
- real /proc system monitoring — processes, per-core CPU, memory, disks, network rates, uptime, loadavg (2026-12-06, `bf7d6b2`)
- Add CONTRIBUTING.md (2026-12-02, `5a09e51`)
- Add module(s) extracted from SigmaOS-system monolith (2026-11-21, `51c3740`)
- add sigmasystemmonitor module (hardened singleton) (2026-11-21, `c6cae0a`)
- Add .gitignore policy: *.md files moved to Wikis (2026-11-20, `c6aeffe`)
- Add README and LICENSE (2026-11-16, `5756c69`)
- Add system-monitor component domain model (2026-11-16, `5b05843`)

### Fixed

- replace phantom Component boilerplate in main.rs with compiling entry (2026-11-17, `04b3563`)

### Changed

- Replace stub with /proc system monitor (2026-12-08, `4c0fd6e`)
- tools-sigmaos.sh: replace stub with working interconnect tool (2026-12-08, `73ebece`)
- Improve system monitor with proper CLI and list methods (2026-11-30, `0fb8bb0`)
- Update wiki: Standardize format with AAA pattern, principles, architecture (2026-11-22, `c246b65`)
- drop stale SigmaOS-system dependency (monolith extracted) (2026-11-21, `c9653fe`)
- Initial wiki content for SigmaOS-SigmaOS-system-monitor component (2026-11-20, `d79eee2`)
- Initial wiki content for SigmaOS-SigmaOS-system-monitor component (2026-11-20, `021fe51`)
- Remove build artifacts and ignore target dir (2026-11-16, `11c1138`)
