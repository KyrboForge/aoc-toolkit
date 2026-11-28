use minijinja::{
    Environment,
    Error,
    UndefinedBehavior,
    syntax::SyntaxConfig,
    value::Serde,
};
use serde::Serialize;

pub struct TemplateEngine {
    environment: Environment<'static>,
}

impl TemplateEngine {
    #[must_use]
    pub fn new() -> Self {
        let mut environment = Environment::new();

        environment.set_undefined_behavior(
            UndefinedBehavior::Strict,
        );

        environment.set_syntax(
            SyntaxConfig::builder()
                .keep_trailing_newline(true)
                .build()
                .expect("Default template syntax must be valid"),
        );

        Self { environment }
    }

    /// # Errors
    ///
    /// Returns an error if the template is invalid.
    pub fn register(
        &mut self,
        name: &'static str,
        source: &'static str,
    ) -> Result<(), Error> {
        self.environment.add_template(name, source)
    }

    /// # Errors
    ///
    /// Returns an error if the template cannot be rendered.
    pub fn render<T: Serialize>(
        &self,
        name: &str,
        context: T,
    ) -> Result<String, Error> {
        self.environment
            .get_template(name)?
            .render(Serde(&context))
    }
}

impl Default for TemplateEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::TemplateEngine;
    use serde::Serialize;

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
}