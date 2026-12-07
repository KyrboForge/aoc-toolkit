//! Invented demo puzzle "lantern shelf": lines of `<colour> <count>`.

use aoc_toolkit::core::Day;

#[derive(Default)]
pub struct Solver {
    shelves: Vec<(String, u32)>,
}

impl Day for Solver {
    fn parse(&mut self, data: String) {
        self.shelves = data
            .lines()
            .filter_map(|line| line.split_once(' '))
            .filter_map(|(colour, count)| Some((colour.to_owned(), count.parse().ok()?)))
            .collect();
    }

    fn task1(&self) -> String {
        self.shelves
            .iter()
            .map(|(_, count)| count)
            .sum::<u32>()
            .to_string()
    }

    fn task2(&self) -> String {
        self.shelves
            .iter()
            .max_by_key(|(_, count)| *count)
            .map_or_else(String::new, |(colour, _)| colour.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solver() -> Solver {
        let mut solver = Solver::default();
        solver.parse("plum 2\nteal 5".to_owned());
        solver
    }

    #[test]
    fn task1() {
        assert_eq!(solver().task1(), "7");
    }

    #[test]
    fn task2() {
        assert_eq!(solver().task2(), "teal");
    }
}
