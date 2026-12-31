use flowptt::exe_swap::ExeSwap;
use flowptt::this_build;

pub(crate) use crate::shared_computer::Computer;
use crate::shared_computer::THIS;

impl Computer {
    pub(crate) fn of_this_build() -> Self {
        Self::with(&[("LICENSE-MIT", "MIT of this version")])
    }

    pub(crate) fn swap_of_this_build(&self) -> ExeSwap {
        self.swap(this_build::VERSION)
    }

    pub(crate) fn swap_in_a_folder_that_takes_no_files(&self) -> ExeSwap {
        ExeSwap::new(
            self.path_of("missing").join("flowptt.exe"),
            this_build::version(),
            self.record(),
        )
    }

    pub(crate) fn assert_nothing_waits(&self) {
        self.assert_files(&[
            ("flowptt.exe", THIS),
            ("LICENSE-MIT", "MIT of this version"),
        ]);
        assert!(!self.record().exists());
    }
}
