# Provenance of the Horizon base

Fenrir Client's engine starts from an unmodified copy of Horizon, a Rust reimplementation of
Minecraft: Java Edition 26.3. This file records where that copy came from and what licence it
is under, so the base can be checked later.

## The base

| | |
|---|---|
| Upstream project | Horizon, `github.com/horizon-rust/horizon` (deleted, returns 404 since about 2026-11-25) |
| Copied from | Public mirror `https://github.com/eltanschauung/horizon` |
| Pinned commit | `6a8111506673c9b1c39b5cdaf3ad21ba2e1b792e` |
| Commit date | 2026-11-20 00:52:08 +0100 (2026-11-19 23:52 UTC) |
| Commit author | Nikita Maximilian Grimm |
| Commit message | `parity(items): compare stacks' enchantments as a map, whatever their order (#18544)` |
| Licence at that commit | GNU LGPL-3.0-or-later (`LICENSE`, and `license = "LGPL-3.0-or-later"` in `Cargo.toml`) |
| Copy taken | 2026-12-02 (UTC) |

The first commit in this repository ("Horizon base") is the tree of that commit, byte for byte,
without its history. Its parent history lives in the mirror.

## Why this commit

- Horizon was MIT until commit `fb1135c6020b09ba8d4645bd70b0a94a405f8ad1`
  (2026-11-15 21:37 +0100, "docs: change Horizon's licence from MIT to LGPL-3.0-or-later (#17111)").
  Its parent, `59dff1a36bb3a2308f120480e57a2e01c4ba1aae`, is the last MIT commit.
- `6a81115` is the last commit by the upstream Horizon team on the mirror. The mirror owner's own
  later commits (from about 2026-11-24) are not part of this base.
- `sunrise-org/sunrise` is a separately run successor under the PolyForm Shield licence with
  "Sunrise Additional Terms". No code from it is used here, and none may be.

## Why upstream is gone

The cause of the removal of `horizon-rust/horizon` is unconfirmed. No entry was found in GitHub's
public DMCA repository. Treat it as unexplained, not resolved.

## Verification (run 2026-12-02)

Fetching the commit from the mirror:

```
$ git fetch --depth 1 origin 6a8111506673c9b1c39b5cdaf3ad21ba2e1b792e
$ git log -1 --format='%H%n%an <%ae>%n%ci%n%s' FETCH_HEAD
6a8111506673c9b1c39b5cdaf3ad21ba2e1b792e
Nikita Maximilian Grimm <github@nikitagrimm.de>
2026-11-20 00:52:08 +0100
parity(items): compare stacks' enchantments as a map, whatever their order (#18544)
```

Licence and tree at that commit:

```
$ head -2 LICENSE
                   GNU LESSER GENERAL PUBLIC LICENSE
                       Version 3, 29 June 2007
$ grep -m1 -n 'license' Cargo.toml
86:license = "LGPL-3.0-or-later"
$ grep -c 'crates/horizon-' Cargo.toml
73
$ ls crates | grep -c '^sunrise'
0
$ ls LICENSES third_party
LICENSES: GPL-3.0.txt  MIT.txt
third_party: libmimalloc-sys  naga  wgpu-hal
```

The licence switch and the last MIT commit:

```
$ git log -2 --format='%H %ci %an %s' fb1135c6020b09ba8d4645bd70b0a94a405f8ad1
fb1135c6020b09ba8d4645bd70b0a94a405f8ad1 2026-11-15 21:37:34 +0100 Kacper docs: change Horizon's licence from MIT to LGPL-3.0-or-later (#17111)
59dff1a36bb3a2308f120480e57a2e01c4ba1aae 2026-11-15 19:09:07 +0000 Nikita Maximilian Grimm bug(rendering): frame.light_direction is the sun or moon for a shader pack without [shadow] (#17017)
$ git show 59dff1a36bb3a2308f120480e57a2e01c4ba1aae:LICENSE | head -1
MIT License
```
