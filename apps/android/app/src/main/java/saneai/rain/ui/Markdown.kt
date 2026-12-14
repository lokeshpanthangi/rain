package saneai.rain.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.withLink
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/**
 * The bit of Markdown models write in chat: paragraphs, headings, bullet
 * and numbered lists, quotes, code blocks, and inside a line **bold**,
 * *italic*, `code` and [links](https://…). Anything else shows as written.
 * Only http and https links open.
 */
@Immutable
sealed interface Block {
    data class Para(val text: String) : Block
    data class Heading(val text: String) : Block
    data class Item(val marker: String, val text: String, val depth: Int) : Block
    data class Quote(val text: String) : Block
    data class Code(val text: String) : Block
}

private val heading = Regex("""^#{1,6}\s+(.*)$""")
private val bullet = Regex("""^(\s*)[-*+•]\s+(.*)$""")
private val numbered = Regex("""^(\s*)(\d{1,3})[.)]\s+(.*)$""")
private val rule = Regex("""^\s*([-*_])(\s*\1){2,}\s*$""")

fun blocks(text: String): List<Block> {
    val out = ArrayList<Block>()
    val para = StringBuilder()
    fun flush() {
        if (para.isNotEmpty()) out += Block.Para(para.toString())
        para.clear()
    }
    val lines = text.replace("\r\n", "\n").split('\n')
    var i = 0
    while (i < lines.size) {
        val line = lines[i]
        val trimmed = line.trim()
        when {
            trimmed.startsWith("```") -> {
                flush()
                val code = StringBuilder()
                i++
                while (i < lines.size && !lines[i].trim().startsWith("```")) {
                    if (code.isNotEmpty()) code.append('\n')
                    code.append(lines[i])
                    i++
                }
                out += Block.Code(code.toString())
            }
            trimmed.isEmpty() -> flush()
            rule.matches(line) -> flush()
            else -> {
                val h = heading.find(trimmed)
                val b = bullet.find(line)
                val n = numbered.find(line)
                when {
                    h != null -> { flush(); out += Block.Heading(h.groupValues[1].trimEnd('#', ' ')) }
                    b != null -> { flush(); out += Block.Item("•", b.groupValues[2], b.groupValues[1].length / 2) }
                    n != null -> { flush(); out += Block.Item(n.groupValues[2] + ".", n.groupValues[3], n.groupValues[1].length / 2) }
                    trimmed.startsWith(">") -> { flush(); out += Block.Quote(trimmed.removePrefix(">").trim()) }
                    else -> {
                        if (para.isNotEmpty()) para.append('\n')
                        para.append(trimmed)
                    }
                }
            }
        }
        i++
    }
    flush()
    return out
}

/** Inline marks in one block of text. */
fun inline(text: String, code: Color, link: Color): AnnotatedString = buildAnnotatedString {
    var i = 0
    val n = text.length
    while (i < n) {
        val c = text[i]
        // `code`
        if (c == '`') {
            val end = text.indexOf('`', i + 1)
            if (end > i + 1) {
                withStyle(SpanStyle(fontFamily = FontFamily.Monospace, background = code, fontSize = 15.sp)) {
                    append(text, i + 1, end)
                }
                i = end + 1
                continue
            }
        }
        // **bold** or __bold__
        if ((c == '*' || c == '_') && i + 1 < n && text[i + 1] == c) {
            val mark = "$c$c"
            val end = text.indexOf(mark, i + 2)
            if (end > i + 2) {
                withStyle(SpanStyle(fontWeight = FontWeight.Bold)) { append(inline(text.substring(i + 2, end), code, link)) }
                i = end + 2
                continue
            }
        }
        // *italic* or _italic_ (not inside a word for _)
        if ((c == '*' || c == '_') && i + 1 < n && !text[i + 1].isWhitespace() &&
            (c == '*' || i == 0 || !text[i - 1].isLetterOrDigit())
        ) {
            val end = text.indexOf(c, i + 1)
            if (end > i + 1 && !text[end - 1].isWhitespace() && (end + 1 >= n || text[end + 1] != c)) {
                withStyle(SpanStyle(fontStyle = FontStyle.Italic)) { append(inline(text.substring(i + 1, end), code, link)) }
                i = end + 1
                continue
            }
        }
        // [label](https://…)
        if (c == '[') {
            val close = text.indexOf("](", i + 1)
            val stop = if (close > i) text.indexOf(')', close + 2) else -1
            if (close > i + 1 && stop > close + 2) {
                val label = text.substring(i + 1, close)
                val url = text.substring(close + 2, stop).trim()
                if (url.startsWith("https://") || url.startsWith("http://")) {
                    withLink(
                        LinkAnnotation.Url(
                            url,
                            TextLinkStyles(SpanStyle(color = link, textDecoration = TextDecoration.Underline)),
                        ),
                    ) { append(label) }
                } else {
                    append(label)
                }
                i = stop + 1
                continue
            }
        }
        append(c)
        i++
    }
}

/** A reply set out as Markdown. [tail] goes after the last block (the typing caret). */
@Composable
fun MarkdownText(text: String, ink: Color, muted: Color, codeBg: Color, link: Color, tail: String = "") {
    val parts = remember(text) { blocks(text) }
    val body = 17.sp
    val lineHeight = 25.sp
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        if (parts.isEmpty() && tail.isNotEmpty()) Text(tail, color = muted, fontSize = body, lineHeight = lineHeight)
        parts.forEachIndexed { index, block ->
            val last = index == parts.lastIndex
            fun withTail(s: AnnotatedString) = if (last && tail.isNotEmpty()) {
                buildAnnotatedString {
                    append(s)
                    withStyle(SpanStyle(color = muted)) { append(tail) }
                }
            } else {
                s
            }
            when (block) {
                is Block.Para -> Text(withTail(inline(block.text, codeBg, link)), color = ink, fontSize = body, lineHeight = lineHeight)
                is Block.Heading -> Text(
                    withTail(inline(block.text, codeBg, link)),
                    color = ink, fontSize = 18.sp, lineHeight = lineHeight, fontWeight = FontWeight.Bold,
                )
                is Block.Quote -> Row(Modifier.height(IntrinsicSize.Min)) {
                    Box(Modifier.width(3.dp).fillMaxHeight().clip(RoundedCornerShape(2.dp)).background(muted))
                    Spacer(Modifier.width(10.dp))
                    Text(withTail(inline(block.text, codeBg, link)), color = muted, fontSize = body, lineHeight = lineHeight)
                }
                is Block.Item -> Row(Modifier.padding(start = (block.depth * 16).dp)) {
                    Text(block.marker, color = muted, fontSize = body, lineHeight = lineHeight, modifier = Modifier.widthIn(min = 22.dp))
                    Text(withTail(inline(block.text, codeBg, link)), color = ink, fontSize = body, lineHeight = lineHeight)
                }
                is Block.Code -> Box(
                    Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(12.dp))
                        .background(codeBg)
                        .horizontalScroll(rememberScrollState())
                        .padding(horizontal = 12.dp, vertical = 10.dp),
                ) {
                    Text(
                        withTail(AnnotatedString(block.text)),
                        color = ink, fontSize = 14.sp, lineHeight = 20.sp, fontFamily = FontFamily.Monospace, softWrap = false,
                    )
                }
            }
        }
    }
}
