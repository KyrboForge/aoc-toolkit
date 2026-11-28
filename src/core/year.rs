#[macro_export]
macro_rules! year {
    ($year:literal, $($n:literal => $module:ident),* $(,)?) => {
        $(mod $module;)*

        pub static DAYS: &[$crate::core::RegisteredDay] = &[
            $(
                $crate::core::RegisteredDay::new::<$module::Solver>($year, $n)
            ),*
        ];
    };
}
