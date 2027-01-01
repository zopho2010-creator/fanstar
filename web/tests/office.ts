import JSZip from 'jszip';

// A Word and an Excel file with little in them, written by hand: what Excel, Word and the libraries of Bots write differs in such things.
const HEAD = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>', REL = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships', MAIN = 'http://schemas.openxmlformats.org/spreadsheetml/2006/main';
const rels = (...list: Array<[string, string, string?]>) => `${HEAD}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">${list.map(([type, to, more = ''], k) => `<Relationship Id="rId${k + 1}" Type="${REL}/${type}" Target="${to}"${more}/>`).join('')}</Relationships>`;
const pack = (files: Record<string, string>) => { const zip = new JSZip(); for (const [name, text] of Object.entries(files)) zip.file(name, text); return zip.generateAsync({type: 'nodebuffer'}); };

const STYLES = `${HEAD}<styleSheet xmlns="${MAIN}"><numFmts count="1"><numFmt numFmtId="176" formatCode="0.00&quot;元&quot;;[Red]-0.00&quot;元&quot;"/></numFmts>
<fonts count="3"><font><sz val="11"/><color theme="1"/></font><font><b/><sz val="11"/></font><font><b/><sz val="16"/></font></fonts>
<fills count="3"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill><fill><patternFill patternType="solid"><fgColor theme="9" tint="0.8"/><bgColor indexed="64"/></patternFill></fill></fills>
<borders count="2"><border><left/><right/><top/><bottom/></border><border><left/><right/><top style="thin"><color rgb="FF112233"/></top><bottom/></border></borders>
<cellStyleXfs count="1"><xf numFmtId="0"/></cellStyleXfs>
<cellXfs count="8"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/><xf numFmtId="0" fontId="2" fillId="0" borderId="0"><alignment horizontal="center" vertical="center"/></xf><xf numFmtId="0" fontId="1" fillId="2" borderId="0"/><xf numFmtId="14" fontId="0" fillId="0" borderId="0"/>
<xf numFmtId="4" fontId="0" fillId="0" borderId="0"/><xf numFmtId="176" fontId="0" fillId="0" borderId="0"/><xf numFmtId="0" fontId="0" fillId="0" borderId="0"><alignment wrapText="1"/></xf><xf numFmtId="4" fontId="1" fillId="0" borderId="1"/></cellXfs></styleSheet>`;
const THEME = `${HEAD}<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:themeElements><a:clrScheme name="Office"><a:dk1><a:sysClr val="windowText" lastClr="000000"/></a:dk1><a:lt1><a:sysClr val="window" lastClr="FFFFFF"/></a:lt1>${['44546A', 'E7E6E6', '4472C4', 'ED7D31', 'A5A5A5', 'FFC000', '5B9BD5', '70AD47', '0563C1', '954F72'].map((c, k) => `<a:x${k}><a:srgbClr val="${c}"/></a:x${k}>`).join('')}</a:clrScheme></a:themeElements></a:theme>`;
const WORDS = ['日期', '项目', '付款人', '金额', '人均', '机票', '小雨', '住宿 &amp; 订金', '阿哲', '合计'];
const text = (ref: string, n: number, s = 0) => `<c r="${ref}" s="${s}" t="s"><v>${n}</v></c>`, number = (ref: string, v: number, s: number, f = '') => `<c r="${ref}" s="${s}">${f ? `<f>${f}</f>` : ''}<v>${v}</v></c>`;
const FIRST = `${HEAD}<worksheet xmlns="${MAIN}" xmlns:r="${REL}"><sheetFormatPr defaultRowHeight="15"/><cols><col min="1" max="1" width="11.5" customWidth="1"/><col min="2" max="2" width="15" customWidth="1"/><col min="4" max="5" width="13" customWidth="1"/></cols><sheetData>
<row r="1" ht="30" customHeight="1"><c r="A1" s="1" t="inlineStr"><is><r><t>京都</t></r><r><t>旅行花费</t></r><rPh sb="0" eb="1"><t>きょうと</t></rPh></is></c></row>
<row r="2">${['A2', 'B2', 'C2', 'D2', 'E2'].map((r, k) => text(r, k, 2)).join('')}</row>
<row r="3">${number('A3', 46144, 3)}${text('B3', 5)}${text('C3', 6)}${number('D3', 9600, 4)}${number('E3', 1600, 5, 'D3/6')}</row>
<row r="4">${number('A4', 46145, 3)}${text('B4', 7)}${text('C4', 8)}${number('D4', -128.5, 4)}${number('E4', -21.416, 5, 'D4/6')}</row>
<row r="5"><c r="B5" s="6" t="inlineStr"><is><t>门票，含清水寺和岚山两处的联票</t></is></c></row>
<row r="6"><c r="A6" s="7"/>${text('B6', 9, 7)}<c r="C6" s="7"/>${number('D6', 9471.5, 7, 'SUM(D3:D4)')}<c r="E6" s="7"><f>SUM(E3:E4)</f></c></row>
<row r="8"><c r="A8" t="inlineStr"><is><t>这是一段很长的说明，会伸到右边的空格子里去</t></is></c></row>
<row r="9"><c r="A9" t="b"><v>1</v></c><c r="B9" t="e"><v>#DIV/0!</v></c><c r="C9" t="str"><f>"a"</f><v>甲_x000A_乙</v></c></row><row r="10"><c r="C10"><v>50.083333333333336</v></c><c r="D10"><v>123456789012345678</v></c></row>
</sheetData><mergeCells count="1"><mergeCell ref="A1:E1"/></mergeCells><drawing r:id="rId1"/></worksheet>`;
const LONG = `${HEAD}<x:worksheet xmlns:x="${MAIN}"><x:sheetData>${Array.from({length: 3000}, (_, k) => `<x:row r="${k + 1}"><x:c r="A${k + 1}" t="inlineStr"><x:is><x:t>第 ${k + 1} 行</x:t></x:is></x:c><x:c r="AD${k + 1}"><x:v>${k + 1}</x:v></x:c></x:row>`).join('')}</x:sheetData></x:worksheet>`;
export const anExcel = () => pack({
  '_rels/.rels': rels(['officeDocument', 'xl/workbook.xml']), 'xl/_rels/workbook.xml.rels': rels(['worksheet', 'worksheets/sheet1.xml'], ['worksheet', '/xl/worksheets/sheet2.xml'], ['worksheet', 'worksheets/sheet3.xml'], ['styles', 'styles.xml'], ['theme', 'theme/theme1.xml'], ['sharedStrings', 'sharedStrings.xml']),
  'xl/workbook.xml': `${HEAD}<workbook xmlns="${MAIN}" xmlns:r="${REL}"><sheets><sheet name="花费" sheetId="1" r:id="rId1"/><sheet name="每天行程" sheetId="2" r:id="rId2"/><sheet name="看不到的" sheetId="3" state="hidden" r:id="rId3"/></sheets></workbook>`,
  'xl/styles.xml': STYLES, 'xl/theme/theme1.xml': THEME, 'xl/sharedStrings.xml': `${HEAD}<sst xmlns="${MAIN}">${WORDS.map(w => `<si><t>${w}</t></si>`).join('')}</sst>`,
  'xl/worksheets/sheet1.xml': FIRST, 'xl/worksheets/sheet2.xml': LONG, 'xl/worksheets/sheet3.xml': `${HEAD}<worksheet xmlns="${MAIN}"><sheetData/></worksheet>`,
});

const W = 'http://schemas.openxmlformats.org/wordprocessingml/2006/main', p = (words: string, more = '') => `<w:p>${more}<w:r><w:t xml:space="preserve">${words}</w:t></w:r></w:p>`;
const cell = (words: string) => `<w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/></w:tcPr>${p(words)}</w:tc>`, link = (id: string, words: string) => `<w:p><w:hyperlink r:id="${id}"><w:r><w:t>${words}</w:t></w:r></w:hyperlink></w:p>`;
export const aWord = () => pack({
  '[Content_Types].xml': `${HEAD}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>`,
  '_rels/.rels': rels(['officeDocument', 'word/document.xml']), 'word/_rels/document.xml.rels': rels(['hyperlink', 'https://example.com/trains', ' TargetMode="External"'], ['hyperlink', 'javascript:document.title=1', ' TargetMode="External"'], ['styles', 'styles.xml']),
  'word/styles.xml': `${HEAD}<w:styles xmlns:w="${W}"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="等线" w:eastAsia="等线" w:hAnsi="等线"/><w:sz w:val="21"/></w:rPr></w:rPrDefault></w:docDefaults></w:styles>`,
  'word/document.xml': `${HEAD}<w:document xmlns:w="${W}" xmlns:r="${REL}"><w:body><w:p><w:pPr><w:jc w:val="center"/></w:pPr><w:r><w:rPr><w:b/><w:sz w:val="40"/></w:rPr><w:t>京都五日旅行计划</w:t></w:r></w:p>${p('六口人，5 月 2 日出发，5 月 6 日返回。老人走路不多，每天最多安排三处，下午四点前回到住处。')}
<w:tbl><w:tblPr><w:tblBorders>${['top', 'left', 'bottom', 'right', 'insideH', 'insideV'].map(s => `<w:${s} w:val="single" w:sz="4" w:color="888888"/>`).join('')}</w:tblBorders></w:tblPr>${[['日期', '上午', '下午'], ['5 月 2 日', '到达，办理入住', '锦市场'], ['5 月 3 日', '清水寺', '二年坂']].map(r => `<w:tr>${r.map(cell).join('')}</w:tr>`).join('')}</w:tbl>
${link('rId1', '车次表')}${link('rId2', '不该能点')}<w:p><w:r><w:br w:type="page"/></w:r></w:p>${p('第二页的内容')}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr></w:body></w:document>`,
});
