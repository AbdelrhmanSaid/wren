//! The clipboard as other apps see it, by way of `pbcopy` and `pbpaste`.

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    let tests: [(&str, fn()); 4] = [
        ("the_old_content_is_back_after_a_paste", mac::the_old_content_is_back_after_a_paste),
        ("a_slow_app_still_gets_the_text", mac::a_slow_app_still_gets_the_text),
        ("a_text_that_nobody_reads_stays", mac::a_text_that_nobody_reads_stays),
        ("something_copied_in_the_meantime_stays", mac::something_copied_in_the_meantime_stays),
    ];
    for (name, test) in tests {
        test();
        println!("test {name} ... ok");
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use std::io::Write;
    use std::process::{Command, Stdio};
    use std::time::Duration;

    use objc2_foundation::{NSDate, NSRunLoop};
    use wren_lib::clipboard::{give_back, leave, lend, wait};

    /// Runs `work` on another thread while this one answers macOS, as the app's main thread does.
    fn aside<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
        let working = std::thread::spawn(work);
        while !working.is_finished() {
            NSRunLoop::currentRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(0.02));
        }
        working.join().unwrap()
    }

    fn copy(text: &'static str) {
        aside(move || {
            let mut pbcopy = Command::new("pbcopy").env("LANG", "en_US.UTF-8").stdin(Stdio::piped()).spawn().unwrap();
            pbcopy.stdin.take().unwrap().write_all(text.as_bytes()).unwrap();
            assert!(pbcopy.wait().unwrap().success());
        });
    }

    fn read() -> String {
        let output = Command::new("pbpaste").env("LANG", "en_US.UTF-8").output().unwrap();
        String::from_utf8(output.stdout).unwrap()
    }

    fn paste() -> String {
        aside(read)
    }

    /// Lends `text`, and has an app read it after `delay`.
    fn dictate(text: &str, delay: Duration) {
        let loan = lend(text);
        let (pasted, arrived) = aside(move || {
            let app = std::thread::spawn(move || {
                std::thread::sleep(delay);
                read()
            });
            let arrived = wait(&loan.read, Duration::from_secs(10));
            (app.join().unwrap(), arrived)
        });
        assert_eq!(pasted, text);
        assert!(arrived);
        give_back(loan.version);
    }

    pub fn the_old_content_is_back_after_a_paste() {
        copy("before");
        dictate("Hello, مرحبا", Duration::ZERO);
        assert_eq!(paste(), "before");
    }

    pub fn a_slow_app_still_gets_the_text() {
        copy("before");
        dictate("Slowly", Duration::from_millis(1500));
        assert_eq!(paste(), "before");
    }

    pub fn a_text_that_nobody_reads_stays() {
        copy("before");
        let loan = lend("Unread");
        assert!(!aside(move || wait(&loan.read, Duration::from_millis(700))));
        assert!(leave(loan.version, "Unread"));
        assert_eq!(paste(), "Unread");
    }

    pub fn something_copied_in_the_meantime_stays() {
        let loan = lend("Hello");
        copy("newer");
        give_back(loan.version);
        assert_eq!(paste(), "newer");
        let loan = lend("Hello");
        copy("newest");
        assert!(!leave(loan.version, "Hello"));
        assert_eq!(paste(), "newest");
    }
}
