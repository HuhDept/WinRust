//! What one drive answers to a query: without what the user excluded, and with the right files also when its service is older
//! than this program. Such a service takes a term or a line that it does not know yet for a part of the name and finds nothing.
use super::{Exclude, ask, has_type, hidden, request, types_of};
use std::io;

/// `ask` with the user's exclusions. The service drops excluded paths before it cuts its reply to 100, so a big excluded
/// folder cannot crowd out the rest. When it finds nothing it is asked again as an older one: for the words without the types
/// (`ext:`), then without the exclusions, too. Either way the reply is filtered here as well. None also for a drive that is
/// excluded as a whole.
pub fn ask_excluding(d: char, q: &str, rules: &[Exclude]) -> Option<io::Result<String>> {
    ask_through(d, q, rules, |q| ask(d, q))
}

/// `send` asks drive `d`'s service.
fn ask_through(d: char, q: &str, rules: &[Exclude], send: impl Fn(&str) -> Option<io::Result<String>>) -> Option<io::Result<String>> {
    let mine: Vec<&Exclude> = rules.iter().filter(|r| r.drive.is_none_or(|x| x == d)).collect();
    if mine.iter().any(|r| r.hides_drive(d)) {
        return None;
    }
    let lower = q.to_lowercase();
    let (types, words): (Vec<&str>, Vec<&str>) = lower.split_whitespace().partition(|t| types_of(t).is_some());
    let nothing = |r: &io::Result<String>| matches!(r, Ok(s) if s.is_empty());
    let mut reply = send(&request(q, &mine))?;
    // not for a further page ("page:2"): that of the words alone holds other files
    let untyped = nothing(&reply) && !types.is_empty() && words.first().is_some_and(|w| !w.starts_with("page:"));
    let words = words.join(" ");
    if untyped {
        reply = send(&request(&words, &mine))?;
    }
    if nothing(&reply) && !mine.is_empty() {
        reply = send(if untyped { &words } else { q })?;
    }
    if mine.is_empty() && !untyped {
        return Some(reply);
    }
    let fits = |l: &&str| !hidden(rules, l) && (!untyped || types.iter().all(|t| types_of(t).is_some_and(|t| has_type(l, t))));
    Some(reply.map(|s| s.lines().filter(fits).map(|l| format!("{l}\n")).collect()))
}

#[cfg(test)]
mod tests {
    use super::super::parse_excludes;
    use super::*;

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Service {
        BeforeExclusions,
        BeforeTypes,
        Current,
    }

    /// Finds the files with every term in their name. A term or a line that the service does not know yet is one of them, too.
    fn answer(service: Service, question: &str) -> String {
        let (terms, rules) = if service == Service::BeforeExclusions { (question, "") } else { question.split_once('\n').unwrap_or((question, "")) };
        let (terms, rules) = (terms.to_lowercase(), parse_excludes(rules));
        let fits = |path: &str, term: &str| match types_of(term) {
            Some(types) if service == Service::Current => has_type(path, types),
            _ => path.rsplit('\\').next().unwrap().contains(term),
        };
        let found = [r"D:\report.xlsx", r"D:\report.docx", r"D:\Old\report.xls", r"D:\costs.xlsx"].into_iter();
        found.filter(|p| terms.split_whitespace().all(|t| fits(p, t)) && !hidden(&rules, p)).map(|p| format!("{p}\n")).collect()
    }

    /// The reply, and how many questions it took.
    fn asked(service: Service, q: &str, rules: &[Exclude]) -> (String, usize) {
        let times = std::cell::Cell::new(0);
        let reply = ask_through('D', q, rules, |question| {
            times.set(times.get() + 1);
            Some(Ok(answer(service, question)))
        });
        (reply.unwrap().unwrap(), times.get())
    }

    #[test]
    fn an_older_service_is_asked_again_without_what_it_does_not_know() {
        let old = parse_excludes("old");
        for (service, words, types, both) in [(Service::BeforeExclusions, 2, 2, 3), (Service::BeforeTypes, 1, 2, 2), (Service::Current, 1, 1, 1)] {
            for (q, rules, files, questions) in [
                ("report", &old[..], "D:\\report.xlsx\nD:\\report.docx\n", words),
                ("report ext:xls,xlsx", &[], "D:\\report.xlsx\nD:\\Old\\report.xls\n", types),
                ("report EXT:xls,xlsx", &old, "D:\\report.xlsx\n", both),
            ] {
                assert_eq!(asked(service, q, rules), (files.to_string(), questions), "{service:?}: {q}");
            }
        }
    }

    #[test]
    fn nothing_found_is_asked_again_only_where_an_older_service_would_know_more() {
        // the second page of the words alone holds other files
        for (q, questions) in [("offer", 1), ("ext:pdf", 1), ("report ext:pdf", 2), ("page:2 report ext:pdf", 1), ("ext:pdf page:2 report", 1)] {
            assert_eq!(asked(Service::Current, q, &[]), (String::new(), questions), "{q}");
        }
    }
}
