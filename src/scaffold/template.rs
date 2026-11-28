mod tests;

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
mod tests;