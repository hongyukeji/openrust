use super::from_html;

#[test]
fn paragraphs_links_and_headings() {
    let text = from_html(
        "<h1>Your order\n shipped</h1><p>Hi <b>Taylor</b>,\n   order #42 is on its way.</p>\
         <p><a href=\"https://acme.test/track\">Track your order</a></p>\
         <p>Questions? <a href=\"mailto:help@acme.test\">help@acme.test</a> or \
         <a href=\"https://acme.test\">https://acme.test</a></p>",
    );

    assert_eq!(
        text,
        "Your order shipped\n==================\n\n\
         Hi Taylor, order #42 is on its way.\n\n\
         Track your order: https://acme.test/track\n\n\
         Questions? help@acme.test or https://acme.test"
    );
}

#[test]
fn escaped_values_decode_once_and_markup_inside_them_stays_text() {
    let text = from_html(
        "<p>Q&amp;A with &lt;b&gt;Ann&lt;/b&gt; &copy; Acme&nbsp;Inc &amp;amp; &#x1F600; &bogus;</p>",
    );

    assert_eq!(text, "Q&A with <b>Ann</b> © Acme Inc &amp; 😀 &bogus;");
}

#[test]
fn layout_tables_are_blocks_and_data_tables_are_rows() {
    let text = from_html(
        "<table role=\"presentation\"><tr><td>Acme</td></tr><tr><td>Body</td></tr></table>\
         <table><thead><tr><th>Item</th><th>Price</th></tr></thead>\
         <tbody><tr><td>Mug<td>$12</tr><tr><td>Tee</td><td>$20</td></tr></tbody></table>",
    );

    assert_eq!(text, "Acme\n\nBody\n\nItem | Price\nMug | $12\nTee | $20");
}

#[test]
fn quotes_lists_breaks_and_preformatted_text() {
    let text = from_html(
        "<blockquote><p>Arriving Friday</p><p>Signed for</p></blockquote>\
         <ul><li>One<li>Two</ul><ol><li>First</li><li><p>Second</p><p>more</p></li></ol>\
         <p>Line one<br>Line two</p><pre>  keep\n    this</pre><hr>",
    );

    assert_eq!(
        text,
        "    Arriving Friday\n\n    Signed for\n\n\
         - One\n- Two\n\n\
         1. First\n2. Second\n   more\n\n\
         Line one\nLine two\n\n  keep\n    this\n\n---"
    );
}

#[test]
fn heads_styles_scripts_comments_and_images_without_alt_text_disappear() {
    let text = from_html(
        "<!DOCTYPE html><html><head><title>Acme</title><style>p { color: red; }</style></head>\
         <body><!-- hidden --><script>alert(1)</script><img src=\"a.png\"><img src=\"b.png\" alt=\"Logo\">\
         <p>Shown</p></body></html>",
    );

    assert_eq!(text, "Logo\n\nShown");
}

#[test]
fn broken_markup_still_gives_its_text() {
    assert_eq!(
        from_html("<p>Open <b>bold</p><p>Next</i> 3 < 4 <"),
        "Open bold\n\nNext 3 < 4 <"
    );
    assert_eq!(
        from_html("<a href='https://acme.test'"),
        "https://acme.test"
    );
}
