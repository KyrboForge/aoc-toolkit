pub(crate) type TemplateDefinition = (&'static str, &'static str);

pub(crate) const SHARED_PROJECT_TEMPLATES: &[TemplateDefinition] = &[
    (
        "aoc.toml",
        include_str!("../../templates/shared/aoc.toml.j2"),
    ),
    (
        "README.md",
        include_str!("../../templates/shared/README.md.j2"),
    ),
    (
        "AGENTS.md",
        include_str!("../../templates/shared/AGENTS.md.j2"),
    ),
    (
        "CLAUDE.md",
        include_str!("../../templates/shared/CLAUDE.md.j2"),
    ),
];
