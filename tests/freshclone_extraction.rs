//! Fixture tests for the fresh-clone step extraction (DDL-c0a9.7).

use dulce_de_leche::e2e::freshclone::{
    QuickstartStep, StepPlan, StepSource, extract_quickstart_plan,
};

const TAGGED_README: &str = r#"# My tool

A demo tool.

## Install

Install it with cargo:

```sh install
cargo install --path .
```

Then configure:

```sh
ddl init
```
"#;

const QUICKSTART_README: &str = r#"# My tool

Some intro prose that must be ignored.

## Quickstart

Run the setup:

```bash
ddl init --gates
just e2e
```

## License

```sh
echo this must be ignored
```
"#;

const MIXED_README: &str = r#"# Mixed

```python
print("not shell")
```

## Install

```bash install
cargo install mytool
```

## Quickstart

```sh
mytool init
```

```sh install
mytool verify
```

Random prose, then a tagged block at top level:

```console install-tools
mytool doctor
```
"#;

const EMPTY_README: &str = r#"# Nothing here

Just prose and an unrelated block:

```python
print("hi")
```

```sh
```
"#;

const EDGE_README: &str = r#"# Edge

## QUICKSTART (case-insensitive heading)

```console
$ first prompt line
> second prompt style
plain line
```

Nested fence stays inside the outer block:

````sh install
echo "outer"
```python
print("inner is just text")
```
echo "still outer"
````

## Details

```sh
echo no section, no tag
```
"#;

const SPELLINGS_README: &str = "# T\n\n## Install\n\n```sh\n# install via cargo\ncargo install --path .\n```\n\n## Quickstart\n\n```bash INSTALL-TOOLS\nmytool up\n```\n\n```SHELL quickstart\nmytool check\n```\n";

const SECTION_SCOPING_README: &str =
    "# T\n\n## Quickstart\n\n```sh install\nfirst\n```\n\n```sh\nsecond\n```\n";

const SECTION_END_README: &str = "# T\n\n## Quickstart\n\n### Sub\n\n```sh\nstill in\n```\n\n## Other\n\n```sh\nout\n```\n\n## Quickstart\n\n```sh\nback in\n```\n";

fn steps(readme: &str) -> Vec<QuickstartStep> {
    let StepPlan::Steps(steps) = extract_quickstart_plan(readme) else {
        panic!("expected steps, got empty plan");
    };
    steps
}

fn commands(readme: &str) -> Vec<Vec<String>> {
    steps(readme)
        .iter()
        .map(|step| step.commands.clone())
        .collect()
}

fn sources(readme: &str) -> Vec<StepSource> {
    steps(readme).iter().map(|step| step.source).collect()
}

#[test]
fn tagged_blocks_extracted_in_order() {
    let found = steps(TAGGED_README);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].index, 0);
    assert_eq!(found[0].source, StepSource::Tagged);
    assert_eq!(found[0].commands, ["cargo install --path ."]);
    assert_eq!(found[0].title, "Install it with cargo:");
}

#[test]
fn quickstart_section_blocks_extracted_in_order() {
    let found = steps(QUICKSTART_README);
    assert!(found.len() == 1 && found[0].source == StepSource::Quickstart);
    assert_eq!(
        commands(QUICKSTART_README),
        [vec!["ddl init --gates", "just e2e"]]
    );
}

#[test]
fn mixed_sources_keep_document_order() {
    assert_eq!(
        sources(MIXED_README),
        [
            StepSource::Tagged,
            StepSource::Quickstart,
            StepSource::Tagged,
            StepSource::Tagged
        ]
    );
    assert_eq!(
        commands(MIXED_README),
        [
            vec!["cargo install mytool"],
            vec!["mytool init"],
            vec!["mytool verify"],
            vec!["mytool doctor"],
        ]
    );
    for (index, step) in steps(MIXED_README).iter().enumerate() {
        assert_eq!(step.index, index);
    }
}

#[test]
fn unrelated_blocks_yield_empty_plan() {
    assert_eq!(extract_quickstart_plan(EMPTY_README), StepPlan::Empty);
    assert_eq!(extract_quickstart_plan(""), StepPlan::Empty);
    assert_eq!(
        extract_quickstart_plan("```sh install\ncargo x\n"),
        StepPlan::Empty
    );
    assert!(extract_quickstart_plan(EMPTY_README).is_empty());
}

#[test]
fn edge_cases_language_hints_and_nested_fences() {
    let found = steps(EDGE_README);
    assert_eq!(
        commands(EDGE_README)[0],
        ["first prompt line", "second prompt style", "plain line"]
    );
    assert_eq!(
        commands(EDGE_README)[1],
        [
            "echo \"outer\"",
            "```python",
            "print(\"inner is just text\")",
            "```",
            "echo \"still outer\"",
        ]
    );
    assert_eq!(found.len(), 2);
    assert_eq!(
        sources(EDGE_README),
        [StepSource::Quickstart, StepSource::Tagged]
    );
}

#[test]
fn marker_comment_channel_and_tag_spellings() {
    let found = steps(SPELLINGS_README);
    assert_eq!(found.len(), 3);
    assert_eq!(
        commands(SPELLINGS_README),
        [
            vec!["cargo install --path ."],
            vec!["mytool up"],
            vec!["mytool check"],
        ]
    );
    assert_eq!(sources(SPELLINGS_README), [StepSource::Tagged; 3]);
}

#[test]
fn tagged_block_inside_quickstart_section_is_tagged() {
    assert_eq!(
        sources(SECTION_SCOPING_README),
        [StepSource::Tagged, StepSource::Quickstart]
    );
}

#[test]
fn quickstart_section_ends_at_same_or_higher_heading() {
    assert_eq!(sources(SECTION_END_README).len(), 2);
    assert_eq!(
        commands(SECTION_END_README),
        [vec!["still in"], vec!["back in"]]
    );
}
