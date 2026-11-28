#[cfg(test)]
mod tests {
    use serde::Serialize;
    use crate::scaffold::template::TemplateEngine;

    #[derive(Serialize)]
    struct Context {
        name: &'static str,
    }

    #[test]
    fn renders_registered_template() {
        let mut engine = TemplateEngine::new();

        engine
            .register("hello", "Hello {{ name }}!")
            .unwrap();

        let result = engine
            .render("hello", Context { name: "Rust" })
            .unwrap();

        assert_eq!(result, "Hello Rust!");
    }

    #[test]
    fn rejects_missing_context_variable() {
        let mut engine = TemplateEngine::new();

        engine
            .register("hello", "{{ missing }}")
            .unwrap();

        let result = engine.render(
            "hello",
            Context { name: "Rust" },
        );

        assert!(result.is_err());
    }

    #[test]
    fn rejects_unknown_template() {
        let engine = TemplateEngine::new();

        let result = engine.render(
            "unknown",
            Context { name: "Rust" },
        );

        assert!(result.is_err());
    }

    #[test]
    fn rejects_invalid_template_syntax() {
        let mut engine = TemplateEngine::new();

        let result = engine.register(
            "invalid",
            "{% if name %}",
        );

        assert!(result.is_err());
    }

    #[test]
    fn preserves_trailing_newline() {
        let mut engine = TemplateEngine::new();

        engine
            .register("hello", "Hello {{ name }}!\n")
            .unwrap();

        let result = engine
            .render("hello", Context { name: "Rust" })
            .unwrap();

        assert_eq!(result, "Hello Rust!\n");
    }

    #[derive(Serialize)]
    struct OptionalContext {
        binary: Option<&'static str>,
    }

    #[test]
    fn renders_optional_value_when_present() {
        let mut engine = TemplateEngine::new();

        engine
            .register(
                "config",
                "{% if binary %}binary = \"{{ binary }}\"{% endif %}",
            )
            .unwrap();

        let result = engine
            .render(
                "config",
                OptionalContext {
                    binary: Some("aoc-local"),
                },
            )
            .unwrap();

        assert_eq!(result, "binary = \"aoc-local\"");
    }

    #[test]
    fn omits_optional_value_when_absent() {
        let mut engine = TemplateEngine::new();

        engine
            .register(
                "config",
                "{% if binary %}binary = \"{{ binary }}\"{% endif %}",
            )
            .unwrap();

        let result = engine
            .render(
                "config",
                OptionalContext { binary: None },
            )
            .unwrap();

        assert!(result.is_empty());
    }
}