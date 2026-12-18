use libtest_mimic::{Failed, Trial};
use proptest::strategy::Strategy;
use proptest::test_runner::{Config, TestCaseError, TestRunner};

#[derive(Default)]
pub struct Suite {
    trials: Vec<Trial>,
    area: Vec<&'static str>,
}

impl Suite {
    pub fn area(&mut self, name: &'static str, body: impl FnOnce(&mut Self)) {
        self.area.push(name);
        body(self);
        self.area.pop();
    }

    fn qualified(&self, name: &str) -> String {
        let mut full = self.area.join("::");
        full.push_str("::");
        full.push_str(name);
        full
    }

    pub fn test(&mut self, name: impl AsRef<str>, body: impl FnOnce() + Send + 'static) {
        let name = self.qualified(name.as_ref());
        self.trials.push(Trial::test(name, move || {
            body();
            Ok(())
        }));
    }

    /// A test that is ignored when what it needs is not installed.
    pub fn optional(&mut self, name: impl AsRef<str>, available: bool, body: impl FnOnce() + Send + 'static) {
        let name = self.qualified(name.as_ref());
        self.trials.push(
            Trial::test(name, move || {
                body();
                Ok(())
            })
            .with_ignored_flag(!available),
        );
    }

    pub fn property<S: Strategy + 'static>(
        &mut self,
        name: &str,
        cases: u32,
        strategy: fn() -> S,
        body: fn(S::Value) -> Result<(), TestCaseError>,
    ) where
        S::Value: 'static,
    {
        let name = self.qualified(name);
        self.trials.push(
            Trial::test(name, move || {
                let mut runner = TestRunner::new(Config { cases, failure_persistence: None, ..Config::default() });
                runner.run(&strategy(), body).map_err(|error| Failed::from(error.to_string()))
            })
            .with_kind("property"),
        );
    }

    pub fn into_trials(self) -> Vec<Trial> {
        self.trials
    }
}
