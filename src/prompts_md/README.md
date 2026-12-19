# `src/prompts_md/`: the three system prompts

`melchior.md`, `balthasar.md` and `caspar.md` are the system prompts of the
three mages. `src/prompts/mod.rs` compiles them into the crate with
`include_str!`, so a change to any of them takes a rebuild.

This copy is the reference for the prompts. The MAGI Python plugin follows
it, not the other way round: when a prompt changes, the change is decided
here.

## The hash guard

`tests/fixtures/prompts.sha256` holds the SHA-256 of each file, and
`prompts::tests_v0_3::test_prompts_match_pinned_sha256` fails as soon as one
of them differs. The guard is there for accidents (a stray reformat, an
editor that saves CRLF), not to block a deliberate edit. When you change a
prompt on purpose, regenerate the fixture in the same commit. From the
repository root:

```
(cd src/prompts_md && sha256sum --text melchior.md balthasar.md caspar.md)
```

Paste the three output lines over the old ones, under the comment header.
`.gitattributes` checks these files out with LF line endings everywhere, so
the hashes hold on a checkout with `core.autocrlf` set.

## The worked example

Each prompt shows one example verdict, outside the verdict markers. It says
`"verdict": "conditional"` on purpose. A model that echoes the example back
must not hand in a clean `approve`, least of all from Caspar's adversarial
seat, and `prompts::tests::test_worked_examples_do_not_ship_an_approve_verdict`
keeps it that way. Its finding also carries `quote`, the field the prompts
ask for when a finding points at a specific line of code.

## No file header

Source files in this crate open with an author, version and date header.
These three don't, for two reasons:

1. They are data, not Rust source.
2. A header would become part of the text every model reads, and since it
   carries the version, the prompts and their hashes would change with
   every release.
