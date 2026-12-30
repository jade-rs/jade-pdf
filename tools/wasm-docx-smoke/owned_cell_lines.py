"""所有PDFの複数行セルを、実際の製品WASM byte APIで照合する。"""


def owned_cell_lines(make_pdf, *, shared_baseline=True):
    """独立した原本座標・文字サイズ・明示空白を持つ一行二列の表を作る。"""
    grid = ' '.join(
        [f'72 {y} m 272 {y} l S' for y in (600, 700)]
        + [f'{x} 600 m {x} 700 l S' for x in (72, 172, 272)]
    )
    control_y = 680 if shared_baseline else 674
    text = ('BT /F1 10 Tf 82 680 Td (    Alpha  ) Tj ET '
            'BT /F1 14 Tf 92 656 Td (Beta) Tj ET '
            f'BT /F1 10 Tf 182 {control_y} Td (Control) Tj ET')
    identifier = 'native-cell-lines' if shared_baseline else 'native-cell-lines-staggered'
    return dict(id=identifier, data=make_pdf(grid + ' ' + text),
                body={}, cell_lines=True, shared_baseline=shared_baseline)


def assert_cell_lines(document, *, shared_baseline):
    """第一セルの表示行・runサイズと、隣の単一行セルの原本の高さを照合する。

    隣のセルの行が6pt下へずれていても、段落の前の空きでその分だけ下げて置く。
    """
    ns = {'w': 'http://schemas.openxmlformats.org/wordprocessingml/2006/main'}
    w = '{' + ns['w'] + '}'
    tables = document.findall('.//w:tbl', ns)
    assert len(tables) == 1, len(tables)
    cells = tables[0].findall('w:tr/w:tc', ns)
    assert len(cells) == 2, len(cells)
    paragraphs = cells[0].findall('w:p', ns)
    actual = [''.join(t.text or '' for t in p.findall('.//w:t', ns))
              for p in paragraphs]
    assert actual == ['    Alpha  ', 'Beta'], actual
    sizes = [[int(s.attrib[w + 'val']) for s in p.findall('.//w:sz', ns)]
             for p in paragraphs]
    assert sizes == [[20], [28]], sizes
    spacing = [p.find('w:pPr/w:spacing', ns).attrib for p in paragraphs]
    assert all(s[w + 'lineRule'] == 'exact' for s in spacing), spacing
    assert int(spacing[0][w + 'line']) > 0
    control = cells[1]
    assert ''.join(t.text or '' for t in control.findall('.//w:t', ns)) == 'Control'
    alignment = control.find('w:tcPr/w:vAlign', ns).attrib[w + 'val']
    control_spacing = control.find('w:p/w:pPr/w:spacing', ns).attrib
    before = int(control_spacing.get(w + 'before', '0'))
    assert alignment == 'top', alignment
    assert before == (200 if shared_baseline else 200 + 6 * 20), control_spacing
    assert int(control_spacing[w + 'line']) == 200, control_spacing
    if shared_baseline:
        assert before == int(spacing[0][w + 'before']), spacing
    return dict(source_lines=actual, font_half_points=sizes,
                single_line_alignment=alignment, single_line_before_twips=before)


def owned_cell_row_heights(make_pdf):
    """40ptと100ptの所有表を作り、平均70ptでは切れる本文行を含める。"""
    grid = ' '.join(
        [f'72 {y} m 272 {y} l S' for y in (600, 700, 740)]
        + [f'{x} 600 m {x} 740 l S' for x in (72, 172, 272)]
    )
    text = []
    for label, y in [('Top', 728), ('Bottom', 688)]:
        text.extend([
            f'BT /F1 10 Tf 82 {y} Td ({label}) Tj ET',
            f'BT /F1 10 Tf 82 {y - 16} Td (Second) Tj ET',
            f'BT /F1 10 Tf 182 {y} Td (Control) Tj ET',
        ])
    return dict(id='native-cell-row-heights',
                data=make_pdf(grid + ' ' + ' '.join(text)),
                body={}, row_heights=[800, 2000])


def owned_overfull_cell(make_pdf):
    """30ptセルへ積むと34ptになる二行を作り、従来本文への退避を検証する。"""
    grid = ' '.join(
        [f'72 {y} m 272 {y} l S' for y in (670, 700)]
        + [f'{x} 670 m {x} 700 l S' for x in (72, 172, 272)]
    )
    text = ('BT /F1 10 Tf 82 680 Td (Alpha) Tj ET '
            'BT /F1 14 Tf 92 674 Td (Beta) Tj ET '
            'BT /F1 10 Tf 182 680 Td (Control) Tj ET')
    return dict(id='native-overfull-cell', data=make_pdf(grid + ' ' + text),
                body={}, overfull_cell=True)


def owned_single_line_styles(make_pdf):
    """6ptと14ptの単一行セルを含む所有表を作り、既定11ptへの退行を検出する。"""
    grid = ' '.join(
        [f'72 {y} m 272 {y} l S' for y in (600, 640)]
        + [f'{x} 600 m {x} 640 l S' for x in (72, 172, 272)]
    )
    text = ('BT /F1 6 Tf 82 620 Td (Small) Tj ET '
            'BT /F1 14 Tf 182 620 Td (Large) Tj ET')
    return dict(id='native-single-line-styles', data=make_pdf(grid + ' ' + text),
                body={}, single_line_styles=[12, 28])
