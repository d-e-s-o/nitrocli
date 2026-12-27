How to package nitrocli
=======================

This document describes how to update the packaged versions of nitrocli.
The packaging repositories are separate from this repository.

Arch Linux
----------

The [Arch Linux package][] is maintained in the official `extra` repository.

Debian
------

The commands in this section are run in a separate checkout of the
`debcargo-conf` repository.

1. Clone or fork the Git repository at
   https://salsa.debian.org/rust-team/debcargo-conf.
2. From the root of the checkout, execute `./update.sh nitrocli`.
3. Review the generated changes and the Debian changelog in
   `src/nitrocli/debian/changelog`, following any instructions printed by
   `update.sh`.
4. Verify that the package builds successfully by running `./build.sh nitrocli`
   in the `build` directory.  (This requires an `sbuild` environment as
   described in the `README.rst` file.)
5. Inspect the generated package by running `dpkg-deb --info` and `dpkg-deb
   --contents` on it.
6. If you have push access to the repository, create the
   `src/nitrocli/debian/RFS` file to indicate that `nitrocli` can be updated.
7. Add and commit your changes.  If you have push access, push them.
   Otherwise create a merge request and indicate that `nitrocli` is ready for
   upload in its description.

For more information, see the [Debian Rust Team Book][], the
[Teams/RustPackaging][] page in the Debian Wiki, and the [README.rst file][]
in the debcargo-conf repository.

For detailed information on the status of the Debian package, check the [Debian
Package Tracker][].

Ubuntu
------

The `nitrocli` package for Ubuntu is automatically generated from the Debian
package.  For detailed information on the status of the Ubuntu package, check
[Launchpad][].

[Arch Linux package]: https://archlinux.org/packages/extra/x86_64/nitrocli/
[Debian Rust Team Book]: https://rust-team.pages.debian.net/book/
[Teams/RustPackaging]: https://wiki.debian.org/Teams/RustPackaging
[README.rst file]: https://salsa.debian.org/rust-team/debcargo-conf/blob/master/README.rst
[Debian Package Tracker]: https://tracker.debian.org/pkg/rust-nitrocli
[Launchpad]: https://launchpad.net/ubuntu/+source/rust-nitrocli
