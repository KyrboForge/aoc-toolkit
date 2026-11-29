use std::error::Error;
use std::fs;

use super::{http, session};

fn read_day_input(year: usize, day: usize) -> Result<String, Box<dyn std::error::Error>> {
    let token = session::get_session()?;

    Ok(http::fetch_input(year, day, &token)?)
}

pub fn get_day_input(year: usize, day: usize) -> Result<String, Box<dyn Error>> {
    let path = std::env::current_dir()?
        .join("inputs")
        .join(year.to_string())
        .join(format!("{day}.txt"));

    if let Ok(cached) = fs::read_to_string(&path)
        && !cached.is_empty()
    {
        return Ok(cached);
    }

    let result = read_day_input(year, day)?;
    fs::create_dir_all(path.parent().unwrap())?;
    fs::write(&path, &result)?;
    Ok(result)
}
