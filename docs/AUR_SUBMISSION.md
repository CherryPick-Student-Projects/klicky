# AUR submission and maintenance

This is a maintainer guide for a future [AUR](https://aur.archlinux.org/) submission. It does not publish a package. The read-only AUR lookup on 3 December 2026 returned no package named `klicky`; recheck ownership and availability before submitting. Downloaded Arch release packages and the proposed official Omarchy package are separate distribution routes.

## Prepare access and a review workspace

Use an Arch x86_64 build environment with `base-devel`, Git, Rust/Cargo, the recipe's dependencies and `namcap`. Run `makepkg` as a regular user. Create an AUR account and register your public SSH key in its profile. Keep the private key local. Verify the AUR host key before accepting a new SSH host prompt.

```sh
ssh -T aur@aur.archlinux.org
```

A successful greeting confirms the account, not permission to modify a package owned by someone else. If `klicky` already exists, coordinate with its maintainer rather than trying to replace it.

From the root of your reviewed Klicky checkout, copy the complete current recipe to a disposable directory:

```sh
klicky_checkout=$(pwd)
aur_workspace=$(mktemp -d)
mkdir "$aur_workspace/recipe"
cp "$klicky_checkout/packaging/arch/PKGBUILD" \
   "$klicky_checkout/packaging/arch/.SRCINFO" \
   "$klicky_checkout/packaging/arch/check-stopped.sh" \
   "$klicky_checkout/packaging/arch/klicky-stopped.hook" \
   "$aur_workspace/recipe/"
cd "$aur_workspace/recipe"
```

These four files belong at the AUR repository root. The current recipe uses a libalpm transaction hook and its helper; it does not use a `klicky.install` script. Copying only `PKGBUILD` and `.SRCINFO` leaves required local sources missing.

## Verify the recipe before publication

The recipe pins `v0.9.0`, with package version `0.9.0-1`. The recipe and downloadable Arch package are available independently of AUR publication. The matching release tag must exist before fetching or publishing this recipe. Check [published releases](https://github.com/Muneer320/klicky/releases), the reviewed [recipe](../packaging/arch/PKGBUILD) and generated [.SRCINFO](../packaging/arch/.SRCINFO) again before publication. A default-branch feature is not automatically part of the released source tag.

```sh
bash -n PKGBUILD
sh -n check-stopped.sh
makepkg --printsrcinfo > .SRCINFO.generated
diff -u .SRCINFO .SRCINFO.generated
makepkg --verifysource
makepkg --cleanbuild --syncdeps
namcap PKGBUILD
namcap klicky-*.pkg.tar.zst
```

`--syncdeps` can request elevated access to install build dependencies. These commands build a package without installing Klicky on the host. Review `namcap` diagnostics and test the resulting package in a disposable Arch environment before publication, including owned service paths, upgrade/removal hooks, sounds and licenses. The hook must refuse upgrade/removal while the packaged binary is running. Physical Omarchy/audio acceptance remains a separate requirement; a successful package build does not qualify it.

For a new upstream release, update `pkgver`, reset `pkgrel` to `1`, verify the resolved `#tag=v$pkgver` source, refresh any changed local-source BLAKE2 checksums and regenerate `.SRCINFO`. For a packaging-only revision, keep `pkgver` and increment `pkgrel`. Review generated metadata rather than editing only one copy.

See the official [makepkg manual](https://man.archlinux.org/man/makepkg.8.en) and [PKGBUILD manual](https://man.archlinux.org/man/PKGBUILD.5.en) for the build flags, source arrays and package metadata.

## First submission or later update

Only continue after maintainer review and explicit publication authorization. With the verified recipe still in `$aur_workspace/recipe`:

```sh
git clone ssh://aur@aur.archlinux.org/klicky.git "$aur_workspace/aur"
cp "$aur_workspace/recipe/PKGBUILD" \
   "$aur_workspace/recipe/.SRCINFO" \
   "$aur_workspace/recipe/check-stopped.sh" \
   "$aur_workspace/recipe/klicky-stopped.hook" \
   "$aur_workspace/aur/"
cd "$aur_workspace/aur"
git diff --check
git status --short
git diff -- PKGBUILD .SRCINFO check-stopped.sh klicky-stopped.hook
git add PKGBUILD .SRCINFO check-stopped.sh klicky-stopped.hook
git diff --cached --check
git diff --cached
```

For an initial submission, the staged diff is the reviewable result. For later updates, use the existing AUR checkout, pull with `git pull --ff-only` before copying, and review the diff against the last published recipe. Do not copy build directories, packages, credentials or the full application repository into AUR.

Once the final staged changes are approved:

```sh
git commit -m "Update klicky packaging"
git push origin HEAD:master
```

Verify the AUR package page, version and source files after the push. Add AUR installation instructions to public guides only once the package is actually available. AUR access, publication, official Omarchy acceptance and the wider distribution tracker [#149](https://github.com/Muneer320/klicky/issues/149) remain separate from merging this document.

## Publication checklist

- [ ] AUR name and maintainer access verified; publication authorized.
- [ ] Released source tag, package version, dependencies and both local-source checksums match.
- [ ] All four source files are present; generated `.SRCINFO` matches the recipe.
- [ ] Clean Arch build, package inspection and isolated lifecycle checks pass.
- [ ] Final staged diff reviewed; no generated packages, private files or unrelated source included.
- [ ] Public AUR metadata verified after publication; user-facing availability updated afterward.
