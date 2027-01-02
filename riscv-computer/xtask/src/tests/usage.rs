use crate::usage::{USAGE, names_no_system};

/// A command whose first word is a serial port names no system. Were a system's name read
/// there, the port would be taken for it, the command would have a word too few, and it would
/// print this help: `board-stands` did, at the bench on 2027-01-01.
#[test]
fn a_command_whose_first_word_is_a_serial_port_names_no_system() {
    let mut ports = Vec::new();
    for line in USAGE.lines() {
        // A command's own line begins two spaces in; what it does is further in.
        let Some(rest) = line
            .strip_prefix("  ")
            .filter(|rest| !rest.starts_with(' '))
        else {
            continue;
        };
        let (command, words) = rest.split_once(' ').unwrap_or((rest, ""));
        let first = words.trim_start().strip_prefix('<');
        let port = first
            .and_then(|first| first.split_once('>'))
            .is_some_and(|(word, _)| word.ends_with("serial port"));
        assert_eq!(names_no_system(command), port, "{command}");
        if port {
            ports.push(command);
        }
    }
    assert_eq!(ports.len(), 11, "{ports:?}");
}
