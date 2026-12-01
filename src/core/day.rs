use crate::core::execution::timed;
use crate::core::{Part, PartResult};

type SolverFactory = fn() -> Box<dyn Day>;

pub trait Day {
    fn parse(&mut self, data: String);
    fn task1(&self) -> String;
    fn task2(&self) -> String;
}

pub struct RegisteredDay {
    pub year: usize,
    pub day: usize,
    solver_factory: SolverFactory,
}

impl RegisteredDay {
    #[must_use]
    pub const fn new<T>(year: usize, day: usize) -> Self
    where
        T: Day + Default + 'static,
    {
        Self {
            year,
            day,
            solver_factory: || Box::new(T::default()),
        }
    }

    #[must_use]
    pub fn run(&self, input: String, part: Option<Part>) -> Vec<PartResult> {
        let mut results = Vec::with_capacity(if part.is_some() { 1 } else { 2 });
        self.run_parts(input, part, |_| {}, |result| results.push(result));
        results
    }

    pub(crate) fn new_solver(&self) -> Box<dyn Day> {
        (self.solver_factory)()
    }

    pub(crate) fn run_parts(
        &self,
        input: String,
        part: Option<Part>,
        mut on_start: impl FnMut(Part),
        mut on_result: impl FnMut(PartResult),
    ) {
        let mut solver = self.new_solver();
        solver.parse(input);

        let parts = [Part::One, Part::Two];
        let selected = part.as_ref().map_or(parts.as_slice(), std::slice::from_ref);

        for &part in selected {
            on_start(part);
            on_result(timed(part, || part.execute(solver.as_ref())));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::panic::{AssertUnwindSafe, catch_unwind};

    use super::{Day, Part, RegisteredDay};

    #[derive(Default)]
    struct PanickingSolver;

    #[derive(Default)]
    struct StatefulSolver(String);

    impl Day for StatefulSolver {
        fn parse(&mut self, data: String) {
            self.0 = data;
        }

        fn task1(&self) -> String {
            self.0.clone()
        }

        fn task2(&self) -> String {
            String::new()
        }
    }

    #[test]
    fn constructs_a_fresh_solver() {
        let day = RegisteredDay::new::<StatefulSolver>(2025, 1);
        let mut first = day.new_solver();
        first.parse("synthetic state".to_owned());
        assert_eq!(first.task1(), "synthetic state");
        assert_eq!(day.new_solver().task1(), "");
    }

    impl Day for PanickingSolver {
        fn parse(&mut self, _data: String) {}

        fn task1(&self) -> String {
            "synthetic result".to_owned()
        }

        fn task2(&self) -> String {
            panic!("synthetic solver failure");
        }
    }

    #[test]
    fn emits_first_part_before_second_part_panics() {
        let day = RegisteredDay::new::<PanickingSolver>(2025, 1);
        let mut completed = Vec::new();
        let mut started = Vec::new();

        let outcome = catch_unwind(AssertUnwindSafe(|| {
            day.run_parts(
                String::new(),
                None,
                |part| started.push(part),
                |result| completed.push(result.part),
            );
        }));

        assert!(outcome.is_err());
        assert_eq!(completed, vec![Part::One]);
        assert_eq!(started, vec![Part::One, Part::Two]);
    }
}
