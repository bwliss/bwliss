# Stable repository draft

nightly is the only active repository right now. when Bwliss cuts a stable release, keep it isolated from nightly using either a dedicated repo (`bwliss/bwliss-stable`) or the reserved `stable` channel prefix below.

## dedicated repo layout (recommended when ready)

- GitHub repo: `bwliss/bwliss-stable` (separate Pages URL and release tags from `bwliss/bwliss` nightly)
- Pages root: `https://bwliss.github.io/bwliss-stable/`
  - `repo-key.asc` (separate signing key recommended, or shared GPG key with distinct `Label`)
  - `stable/rpm/fedora/<ver>/<arch>/repodata/`
  - `stable/rpm/opensuse/<arch>/repodata/`
  - `stable/arch/<arch>/` (mirror of `bwliss.db{,.tar.gz}{,.sig}`)
  - `stable/apt/<distro>/<arch>/` (mirror of `Packages{,.gz}`, `Release`, `InRelease`)
- GitHub Release tags on `bwliss/bwliss-stable`:
  - `repo-stable-arch-{x86_64,aarch64}`
  - `repo-stable-rpm-{fedora,opensuse}-{x86_64,aarch64}`
  - `repo-stable-apt-{debian,ubuntu}-{x86_64,aarch64}`
  - `repo-stable-nix-{x86_64,aarch64}`

## switching it on later

1. create `bwliss/bwliss-stable` and enable GitHub Pages with `build_type: workflow` (`GitHub Actions`).
2. run `release.yml` with `channel: stable` and pass `--repo bwliss/bwliss-stable` to `publish-github-repos.sh` (or use `channel: stable` directly in `bwliss/bwliss` if you'd rather keep one repo with separate tags).
3. update `DEFAULT_CHANNEL` in `packaging/installer/install.sh` once stable is live, keeping `BWLISS_CHANNEL=nightly` opt-in.
