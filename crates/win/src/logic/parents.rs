//! Finds which process shows the window a command-line program runs in.

#[derive(Clone, Debug)]
pub struct Proc {
    pub pid: u32,
    pub parent: u32,
    /// Creation time, any unit that grows.
    pub started: i64,
    pub name: String,
}

const MAX_STEPS: usize = 10;

/// Processes whose windows are worth trying, best first: the program itself, its console host, its
/// parent, the parent's console host and so on. Explorer started everything, so it ends the walk.
pub fn window_hosts(all: &[Proc], pid: u32) -> Vec<u32> {
    let find = |pid: u32| all.iter().find(|p| p.pid == pid && pid != 0);
    let mut out: Vec<u32> = vec![];
    let mut at = find(pid);
    for _ in 0..MAX_STEPS {
        let Some(p) = at else { break };
        if p.name.eq_ignore_ascii_case("explorer.exe") || out.contains(&p.pid) {
            break;
        }
        out.push(p.pid);
        // The classic console window belongs to conhost, which is a child of the shell.
        for c in all.iter().filter(|c| c.parent == p.pid && c.started >= p.started && is_console_host(&c.name)) {
            if !out.contains(&c.pid) {
                out.push(c.pid);
            }
        }
        // Windows reuses process ids: a "parent" younger than its child is somebody else.
        at = find(p.parent).filter(|q| q.started <= p.started);
    }
    out
}
fn is_console_host(name: &str) -> bool {
    ["conhost.exe", "openconsole.exe"].iter().any(|n| n.eq_ignore_ascii_case(name))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn p(pid: u32, parent: u32, started: i64, name: &str) -> Proc {
        Proc { pid, parent, started, name: name.into() }
    }
    #[test]
    fn climbs_to_the_terminal_and_stops_at_explorer() {
        let all = [
            p(10, 4, 1, "explorer.exe"),
            p(20, 10, 2, "WindowsTerminal.exe"),
            p(30, 20, 3, "pwsh.exe"),
            p(31, 30, 3, "OpenConsole.exe"),
            p(40, 30, 4, "claude.exe"),
        ];
        assert_eq!(window_hosts(&all, 40), [40, 30, 31, 20]);
        assert_eq!(window_hosts(&all, 10), [0u32; 0]);
    }
    #[test]
    fn classic_console_host_is_tried_with_its_shell() {
        let all = [p(10, 0, 1, "Explorer.EXE"), p(20, 10, 2, "cmd.exe"), p(21, 20, 2, "conhost.exe"), p(22, 20, 5, "git.exe"), p(30, 20, 3, "node.exe")];
        assert_eq!(window_hosts(&all, 30), [30, 20, 21]);
    }
    #[test]
    fn reused_ids_do_not_mislead() {
        let all = [p(20, 1, 9, "game.exe"), p(30, 20, 3, "node.exe"), p(31, 30, 2, "conhost.exe")];
        assert_eq!(window_hosts(&all, 30), [30]);
    }
    #[test]
    fn odd_trees_end() {
        assert!(window_hosts(&[], 7).is_empty());
        assert!(window_hosts(&[p(0, 0, 0, "")], 0).is_empty());
        assert_eq!(window_hosts(&[p(5, 5, 1, "a.exe")], 5), [5]);
        assert_eq!(window_hosts(&[p(5, 6, 1, "a.exe"), p(6, 5, 1, "b.exe")], 5), [5, 6]);
        let long: Vec<Proc> = (1..50).map(|i| p(i, i - 1, i as i64, "sh.exe")).collect();
        assert_eq!(window_hosts(&long, 49).len(), MAX_STEPS);
    }
}
