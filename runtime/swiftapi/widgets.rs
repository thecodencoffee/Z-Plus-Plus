//! Semantic, server-rendered report widgets. No application data is inserted in script.
use super::ui::escaped;
use super::*;
use std::fmt::Write;

pub(super) fn report(out: &mut String, title: &Value, rows: &Value) -> Option<()> {
    let Data::List(rows) = &rows.data else {
        return None;
    };
    let mut values = vec![];
    let mut categories = std::collections::BTreeSet::new();
    for row in rows {
        let Data::Record(name, fields) = &row.data else {
            return None;
        };
        if name != "!ui:Metric" {
            return None;
        }
        let Data::Number(n) = &fields[2].1.data else {
            return None;
        };
        if !n.is_integer() {
            return None;
        }
        let category = escaped(&fields[1].1)?;
        categories.insert(category.clone());
        values.push((
            escaped(&fields[0].1)?,
            category,
            n.to_integer().to_u32()?,
            escaped(&fields[3].1)?,
        ));
    }
    let max = values.iter().map(|v| v.2).max().unwrap_or(1).max(1);
    write!(out,"<section class='report card'><h2>{}</h2><div class=row><label>Search <input type=search></label><label>Category <select><option value=''>All categories</option>",escaped(title)?).ok()?;
    for category in categories {
        write!(out, "<option>{category}</option>").ok()?;
    }
    out.push_str("</select></label><span role=status></span></div><div class=scroll><table><thead><tr><th scope=col>Name</th><th scope=col>Category</th><th scope=col>Value</th><th scope=col>Details</th></tr></thead><tbody>");
    for (label, category, n, detail) in values {
        write!(out,"<tr><th scope=row>{label}</th><td>{category}</td><td><meter min=0 max={max} value={n} aria-label=\"{label}\"></meter> {n}</td><td><button type=button aria-label=\"View {label}\">View</button><span hidden>{detail}</span></td></tr>").ok()?;
        if out.len() > MAX_BYTES {
            return None;
        }
    }
    out.push_str("</tbody></table></div><dialog aria-label='Details'><h2></h2><p></p><form method=dialog><button>Close</button></form></dialog></section>");
    Some(())
}
