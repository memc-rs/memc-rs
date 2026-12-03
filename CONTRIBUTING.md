# Contributing to Memcrs

This project no longer accepts external contributions. Pull requests will be
closed without review.

## Bug reports

Bug reports are still welcome in the [issue tracker][issue]. Please describe the
behavior you are seeing and include a simple test case that reproduces it.

If you are reporting a security bug, please contact a maintainer privately
instead of opening an issue.

[issue]: https://github.com/memc-rs/memc-rs/issues

## LTS guarantees

memc.rs ≥ 1.0.0 comes with LTS guarantees:

 * A minimum of 2 years of maintenance.
 * A minimum of 1 year before a hypothetical 2.0 release.

The goal of these guarantees is to provide stability to the ecosystem.

## Mininum Supported Rust Version (MSRV)

 * All Memcrs ≥ 1.0.0 releases will support at least a 6-month old Rust
   compiler release.
 * The MSRV will only be increased on 1.x releases.

## Versioning Policy

With Memcrs ≥1.0.0:

 * Patch (1.\_.x) releases _should only_ contain bug fixes or documentation
   changes. Besides this, these releases should not substantially change
   runtime behavior.
 * Minor (1.x) releases may contain new functionality, MSRV increases (see
   above), minor dependency updates, deprecations, and larger internal
   implementation changes.

This is as defined by [Semantic Versioning 2.0](https://semver.org/).
