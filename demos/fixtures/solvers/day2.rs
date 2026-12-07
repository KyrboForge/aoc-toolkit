//! Invented demo puzzle "paper kites": part two is deliberately unfinished.

use aoc_toolkit::core::Day;

#[derive(Default)]
pub struct Solver {
    kites: Vec<String>,
}

impl Day for Solver {
    fn parse(&mut self, data: String) {
        self.kites = data.lines().map(str::to_owned).collect();
    }

    fn task1(&self) -> String {
        self.kites.len().to_string()
    }

    fn task2(&self) -> String {
        panic!("demo: kite knots are not handled yet")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task1() {
        let mut solver = Solver::default();
        solver.parse("red\nblue".to_owned());
        assert_eq!(solver.task1(), "2");
    }

    // Fails on purpose so the demo shows a failing test report.
    #[test]
    fn task2() {
        assert_eq!(Solver::default().task1(), "1", "demo: expected one knot");
    }
}
