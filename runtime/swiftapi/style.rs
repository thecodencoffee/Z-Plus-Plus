//! Shared by the compiler and renderer. A property accepts one declaration,
//! never a selector, URL, at-rule, nested rule, or HTML fragment.
pub fn validate(name: &str, value: &str) -> Result<(), &'static str> {
    let v = value.trim();
    if v.is_empty()
        || v.len() > 256
        || !v
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b" .,-%#()".contains(&b))
        || v.to_ascii_lowercase().contains("url")
        || v.contains("--")
    {
        return Err("use a single CSS value without URLs, variables or markup");
    }
    let valid = match name {
        "position" => matches!(v, "relative" | "absolute" | "fixed" | "static" | "sticky"),
        "display" => matches!(
            v,
            "none" | "block" | "grid" | "flex" | "inline-flex" | "inline-grid"
        ),
        "flex-direction" => matches!(v, "column" | "row" | "column-reverse" | "row-reverse"),
        "flex-wrap" => matches!(v, "wrap" | "nowrap" | "wrap-reverse"),
        "align-items" | "justify-content" | "align-self" | "place-items" => matches!(
            v,
            "start"
                | "end"
                | "flex-start"
                | "flex-end"
                | "center"
                | "stretch"
                | "space-between"
                | "space-around"
                | "space-evenly"
                | "baseline"
        ),
        "opacity" => v.parse::<f64>().is_ok_and(|x| (0.0..=1.0).contains(&x)),
        "padding" | "margin" | "gap" | "width" | "height" | "max-width" | "max-height"
        | "min-height" | "min-width" | "top" | "bottom" | "left" | "right" | "border-radius"
        | "font-size" | "--radius" => {
            let max = match name {
                "padding" | "margin" | "border-radius" => 4,
                "gap" => 2,
                _ => 1,
            };
            let parts = v.split_whitespace();
            parts.clone().count() <= max
                && parts.into_iter().all(|p| {
                    matches!(
                        p,
                        "auto" | "0" | "fit-content" | "max-content" | "min-content"
                    ) || [
                        "px", "rem", "em", "%", "vh", "vw", "dvh", "ch", "vmin", "vmax",
                    ]
                    .iter()
                    .any(|unit| {
                        p.strip_suffix(unit)
                            .and_then(|s| s.parse::<f64>().ok())
                            .is_some_and(|x| {
                                x.is_finite()
                                    && (x >= 0.
                                        || matches!(
                                            name,
                                            "margin" | "left" | "right" | "top" | "bottom"
                                        ))
                            })
                    })
                })
        }
        "grid-template-columns"
        | "grid-template-rows"
        | "grid-column"
        | "grid-row"
        | "flex"
        | "background"
        | "background-color"
        | "box-shadow"
        | "color"
        | "border"
        | "font-family"
        | "font-weight"
        | "line-height"
        | "text-align"
        | "transform"
        | "transition"
        | "overflow"
        | "z-index"
        | "--accent"
        | "--paper"
        | "--ink"
        | "--bg"
        | "--line"
        | "--gap"
        | "--fast" => true,
        _ => return Err("unsupported style property. Use a layout property or a local stylesheet"),
    };
    if valid {
        Ok(())
    } else {
        Err("invalid style value. Check the property and its units")
    }
}
