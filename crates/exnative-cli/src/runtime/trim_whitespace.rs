fn trim_whitespace(source: &Binary, leading: bool, trailing: bool) -> Binary {
    let input = source.as_bytes();
    let mut start = 0;
    let mut end = input.len();
    if leading {
        loop {
            let width = whitespace_width(&input[start..], true);
            if width == 0 {
                break;
            }
            start += width;
        }
    }
    if trailing {
        while let Some(width) = (1..=(end - start).min(3))
            .find(|&width| whitespace_width(&input[end - width..end], true) == width)
        {
            end -= width;
        }
    }
    if start == 0 && end == input.len() {
        source.clone()
    } else {
        source.byte_slice(start, end - start)
    }
}
