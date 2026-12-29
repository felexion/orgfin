// SPDX-License-Identifier: GPL-3.0-or-later
//! The organization's courses and the tracks under each one.
//!
//! Members and enrollments point at this list. Before there was a list, a
//! track was typed by hand; that text stays on the member until it is matched,
//! by [`match_texts`] when it names something on the list, or by the treasurer.

use std::collections::BTreeSet;

use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::common::{audit, clean, required, rule, Res};
use crate::workbook::squash;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackInput {
    pub id: Option<i64>,
    pub name: String,
    pub retired: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CourseInput {
    pub id: Option<i64>,
    /// As lists show it: `BS IT`.
    pub name: String,
    pub full_name: Option<String>,
    pub retired: bool,
    pub tracks: Vec<TrackInput>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub id: i64,
    pub name: String,
    pub retired: bool,
    /// Something is recorded with it, so it can be retired but not removed.
    pub used: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Course {
    pub id: i64,
    pub name: String,
    pub full_name: Option<String>,
    pub retired: bool,
    pub used: bool,
    pub tracks: Vec<Track>,
}

/// Every course in the treasurer's order, retired ones included.
pub fn list(conn: &Connection) -> Res<Vec<Course>> {
    let mut courses: Vec<Course> = conn
        .prepare(
            "SELECT c.id, c.name, c.full_name, c.retired,
                    EXISTS (SELECT 1 FROM member WHERE course_id = c.id)
                 OR EXISTS (SELECT 1 FROM enrollment WHERE course_id = c.id)
               FROM course c ORDER BY c.sort_order, c.id",
        )?
        .query_map([], |r| {
            Ok(Course {
                id: r.get(0)?,
                name: r.get(1)?,
                full_name: r.get(2)?,
                retired: r.get(3)?,
                used: r.get(4)?,
                tracks: Vec::new(),
            })
        })?
        .collect::<Result<_, _>>()?;
    let mut stmt = conn.prepare(
        "SELECT t.id, t.name, t.retired,
                EXISTS (SELECT 1 FROM member WHERE track_id = t.id)
             OR EXISTS (SELECT 1 FROM enrollment WHERE track_id = t.id)
           FROM track t WHERE t.course_id = ?1 ORDER BY t.sort_order, t.id",
    )?;
    for c in &mut courses {
        c.tracks = stmt
            .query_map([c.id], |r| {
                Ok(Track {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    retired: r.get(2)?,
                    used: r.get(3)?,
                })
            })?
            .collect::<Result<_, _>>()?;
    }
    Ok(courses)
}

/// Saves the whole list in the order given. One that is left out is removed,
/// if nothing was recorded with it.
pub fn save(conn: &mut Connection, courses: &[CourseInput]) -> Res<()> {
    let tx = conn.transaction()?;
    write(&tx, courses)?;
    match_texts(&tx)?;
    audit(
        &tx,
        "save_courses",
        "course",
        None,
        None,
        Some(serde_json::to_value(courses)?),
    )?;
    tx.commit()?;
    Ok(())
}

pub(crate) fn write(tx: &Transaction, courses: &[CourseInput]) -> Res<()> {
    let mut names = BTreeSet::new();
    for c in courses {
        let name = required("The course's name", &c.name)?;
        if !names.insert(squash(&name)) {
            return Err(rule(format!("{name} is on the list twice.")));
        }
        let mut tracks = BTreeSet::new();
        for t in &c.tracks {
            let track = required(&format!("Every track's name under {name}"), &t.name)?;
            if !tracks.insert(squash(&track)) {
                return Err(rule(format!("{track} is under {name} twice.")));
            }
        }
    }
    let before = list(tx)?;
    let kept = |id: i64| courses.iter().find(|c| c.id == Some(id));
    let recorded = |name: &str| {
        rule(format!(
            "Members are recorded with {name}, so it can't be removed. Retire it instead."
        ))
    };
    for c in &before {
        for t in &c.tracks {
            if kept(c.id).is_some_and(|k| k.tracks.iter().any(|x| x.id == Some(t.id))) {
                // Out of the way, so two names can trade places.
                tx.execute("UPDATE track SET name = '~' || id WHERE id = ?1", [t.id])?;
            } else if t.used {
                return Err(recorded(&t.name));
            } else {
                tx.execute("DELETE FROM track WHERE id = ?1", [t.id])?;
            }
        }
        if kept(c.id).is_some() {
            tx.execute("UPDATE course SET name = '~' || id WHERE id = ?1", [c.id])?;
        } else if c.used {
            return Err(recorded(&c.name));
        } else {
            tx.execute("DELETE FROM course WHERE id = ?1", [c.id])?;
        }
    }
    for (i, c) in (0i64..).zip(courses) {
        let id = match c.id {
            Some(id) if before.iter().any(|b| b.id == id) => {
                tx.execute(
                    "UPDATE course SET name = ?1, full_name = ?2, retired = ?3, sort_order = ?4 WHERE id = ?5",
                    params![c.name.trim(), clean(&c.full_name), c.retired, i, id],
                )?;
                id
            }
            Some(_) => return Err(rule("That course does not exist.")),
            None => {
                tx.execute(
                    "INSERT INTO course (name, full_name, retired, sort_order) VALUES (?1, ?2, ?3, ?4)",
                    params![c.name.trim(), clean(&c.full_name), c.retired, i],
                )?;
                tx.last_insert_rowid()
            }
        };
        for (k, t) in (0i64..).zip(&c.tracks) {
            let changed = match t.id {
                Some(track) => tx.execute(
                    "UPDATE track SET name = ?1, retired = ?2, sort_order = ?3 WHERE id = ?4 AND course_id = ?5",
                    params![t.name.trim(), t.retired, k, track, id],
                )?,
                None => tx.execute(
                    "INSERT INTO track (course_id, name, retired, sort_order) VALUES (?1, ?2, ?3, ?4)",
                    params![id, t.name.trim(), t.retired, k],
                )?,
            };
            if changed == 0 {
                return Err(rule("That track does not exist."));
            }
        }
    }
    Ok(())
}

/// The course of an organization that has only one.
pub(crate) fn only(conn: &Connection) -> Res<Option<i64>> {
    let (n, id): (i64, Option<i64>) = conn.query_row(
        "SELECT COUNT(*), MIN(id) FROM course WHERE retired = 0",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    Ok(id.filter(|_| n == 1))
}

/// A course and a track of it, as a member has them.
pub(crate) type Choice = (Option<i64>, Option<i64>);

/// What was chosen for a member who had `before`, checked against the list. A
/// retired one can stay, but can't be newly chosen.
pub(crate) fn check(conn: &Connection, chosen: Choice, before: Choice) -> Res<Choice> {
    let courses = list(conn)?;
    let Some(id) = chosen.0.or(only(conn)?) else {
        if courses.iter().any(|c| !c.retired) {
            return Err(rule("Choose the course."));
        }
        return Ok((None, None));
    };
    let course = courses
        .iter()
        .find(|c| c.id == id && (!c.retired || before.0 == Some(id)))
        .ok_or_else(|| rule("Choose a course from the list."))?;
    if let Some(track) = chosen.1 {
        course
            .tracks
            .iter()
            .find(|t| t.id == track && (!t.retired || before.1 == Some(track)))
            .ok_or_else(|| rule(format!("Choose a track of {}.", course.name)))?;
    }
    Ok((Some(id), chosen.1))
}

/// The course, and the track if there is one, that a text names: `BSIT`,
/// `BS IT Networks`, or `Networks` when only one course has that track.
pub(crate) fn read(courses: &[Course], text: &str) -> Option<(i64, Option<i64>)> {
    let key = squash(text);
    if key.is_empty() {
        return None;
    }
    let track = |c: &Course, name: &str| {
        c.tracks
            .iter()
            .find(|t| squash(&t.name) == name)
            .map(|t| t.id)
    };
    for c in courses {
        for name in [Some(&c.name), c.full_name.as_ref()].into_iter().flatten() {
            let name = squash(name);
            if name.is_empty() {
                continue;
            }
            match key.strip_prefix(&name) {
                Some("") => return Some((c.id, None)),
                Some(rest) => {
                    if let Some(t) = track(c, rest) {
                        return Some((c.id, Some(t)));
                    }
                }
                None => {}
            }
        }
    }
    let mut named = courses.iter().filter_map(|c| Some((c.id, track(c, &key)?)));
    match (named.next(), named.next()) {
        (Some((c, t)), None) => Some((c, Some(t))),
        _ => None,
    }
}

/// A track typed by hand that is not on the list.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OldText {
    pub text: String,
    /// The course of the members who have it, when they have one.
    pub course_id: Option<i64>,
    pub course: Option<String>,
    pub members: i64,
}

pub fn old_texts(conn: &Connection) -> Res<Vec<OldText>> {
    let rows = conn
        .prepare(
            "SELECT x.track, x.course_id, c.name, COUNT(DISTINCT x.member_id) FROM (
                 SELECT id AS member_id, track, course_id FROM member
                 UNION SELECT member_id, track, course_id FROM enrollment) x
               LEFT JOIN course c ON c.id = x.course_id
              WHERE x.track IS NOT NULL
              GROUP BY x.track, x.course_id ORDER BY c.sort_order, x.track",
        )?
        .query_map([], |r| {
            Ok(OldText {
                text: r.get(0)?,
                course_id: r.get(1)?,
                course: r.get(2)?,
                members: r.get(3)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

/// Puts everyone with a text on the course and track it means, and clears it.
fn replace_text(tx: &Transaction, text: &str, of: Option<i64>, to: Choice) -> Res<()> {
    for table in ["member", "enrollment"] {
        tx.execute(
            &format!(
                "UPDATE {table} SET course_id = ?1, track_id = ?2, track = NULL
                  WHERE track = ?3 AND course_id IS ?4"
            ),
            params![to.0, to.1, text, of],
        )?;
    }
    Ok(())
}

/// Matches the texts that name a course or a track on the list.
fn match_texts(tx: &Transaction) -> Res<()> {
    let courses = list(tx)?;
    for old in old_texts(tx)? {
        let found = match old.course_id {
            None => read(&courses, &old.text),
            Some(id) => {
                let own: Vec<Course> = courses.iter().filter(|c| c.id == id).cloned().collect();
                read(&own, &old.text)
            }
        };
        if let Some((course, track)) = found {
            replace_text(tx, &old.text, old.course_id, (Some(course), track))?;
        }
    }
    Ok(())
}

/// The treasurer says what a text means. Without a course and a track, the
/// text is only cleared.
pub fn settle_text(
    conn: &mut Connection,
    text: &str,
    of: Option<i64>,
    course: Option<i64>,
    track: Option<i64>,
) -> Res<()> {
    let tx = conn.transaction()?;
    let to = match course.or(of) {
        None => (None, None),
        some => check(&tx, (some, track), (of, None))?,
    };
    replace_text(&tx, text, of, to)?;
    audit(
        &tx,
        "settle_track",
        "course",
        to.0,
        Some(json!(text)),
        Some(json!({ "course": to.0, "track": to.1 })),
    )?;
    tx.commit()?;
    Ok(())
}

/// Sets the course of many members at once, and of their enrollment this
/// semester. A track of another course is taken off.
pub fn set_course(conn: &mut Connection, members: &[i64], course: i64) -> Res<usize> {
    if members.is_empty() {
        return Err(rule("Choose at least one member."));
    }
    let tx = conn.transaction()?;
    check(&tx, (Some(course), None), (None, None))?;
    for &id in members {
        let changed = put(&tx, id, course, None)?;
        if changed == 0 {
            return Err(rule("One of the members does not exist."));
        }
    }
    match_texts(&tx)?;
    audit(
        &tx,
        "set_course",
        "course",
        Some(course),
        None,
        Some(json!({ "members": members })),
    )?;
    tx.commit()?;
    Ok(members.len())
}

fn put(tx: &Transaction, member: i64, course: i64, track: Option<i64>) -> Res<usize> {
    let changed = tx.execute(
        "UPDATE member SET track_id = CASE WHEN course_id = ?1 THEN COALESCE(?2, track_id) ELSE ?2 END, course_id = ?1
          WHERE id = ?3 AND anonymized_at IS NULL",
        params![course, track, member],
    )?;
    follow(tx, member)?;
    Ok(changed)
}

/// Copies the member's course and track to the open semester's enrollment.
/// Earlier semesters keep what they were recorded with.
pub(crate) fn follow(tx: &Transaction, member: i64) -> Res<()> {
    tx.execute(
        "UPDATE enrollment SET (course_id, track_id, track) = (SELECT course_id, track_id, track FROM member WHERE id = ?1)
          WHERE member_id = ?1 AND semester_id IN (SELECT id FROM semester WHERE status = 'open')",
        [member],
    )?;
    Ok(())
}

/// Gives a member who has no course the one a spreadsheet names. Returns
/// whether it did.
pub(crate) fn fill(tx: &Transaction, courses: &[Course], member: i64, text: &str) -> Res<bool> {
    let none: Option<bool> = tx
        .query_row(
            "SELECT course_id IS NULL FROM member WHERE id = ?1",
            [member],
            |r| r.get(0),
        )
        .optional()?;
    if none == Some(true) {
        if let Some((course, track)) = read(courses, text) {
            put(tx, member, course, track)?;
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_names_a_course_or_a_track() {
        let track = |id, name: &str| Track {
            id,
            name: name.into(),
            retired: false,
            used: false,
        };
        let course = |id, name: &str, full: &str, tracks| Course {
            id,
            name: name.into(),
            full_name: Some(full.into()),
            retired: false,
            used: false,
            tracks,
        };
        let list = [
            course(
                1,
                "BS IT",
                "BS Information Technology",
                vec![track(10, "Networks"), track(11, "General")],
            ),
            course(2, "BS Physics", "", vec![track(20, "General")]),
        ];
        let is = |text: &str| read(&list, text);
        assert_eq!(is("bsit"), Some((1, None)));
        assert_eq!(is("BS Information Technology"), Some((1, None)));
        assert_eq!(is("BSIT - Networks"), Some((1, Some(10))));
        assert_eq!(is("NETWORKS"), Some((1, Some(10))));
        assert_eq!(is("BS Physics General"), Some((2, Some(20))));
        // Two courses have it, so it could be either.
        assert_eq!(is("General"), None);
        assert_eq!(is("BSITX"), None);
        assert_eq!(is(" "), None);
    }
}
