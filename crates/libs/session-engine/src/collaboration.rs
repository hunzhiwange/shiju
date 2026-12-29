//! Pure collaboration transitions. The host owns authorization, persistence and dispatch.
pub mod plan;
pub mod planner;
pub mod state;

#[cfg(test)]
mod plan_tests;

#[cfg(test)]
mod state_tests;

#[cfg(test)]
mod planner_tests;
