package io.github.webhookstudios.finch.ui

import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.withLink
import androidx.compose.ui.unit.dp

private val MARKS = Regex("""https?://[^\s<>"”)]+[^\s<>"”).,;:!?]|(?<![\d:])(?:\d{1,2}:)?\d{1,2}:\d{2}(?![\d:])""")

/** "1:02:03" → milliseconds. */
fun clockToMs(text: String): Long = text.split(':').fold(0L) { sum, part -> sum * 60 + part.toLong() } * 1000

/** Show notes, where web addresses open and times such as 12:40 jump to that spot. */
@Composable
fun Notes(text: String, onTime: (Long) -> Unit) {
    val look = TextLinkStyles(SpanStyle(color = sedge.accent))
    val marked = remember(text, look) {
        buildAnnotatedString {
            var at = 0
            for (m in MARKS.findAll(text)) {
                append(text, at, m.range.first)
                val word = m.value
                val link = if (word.startsWith("http")) LinkAnnotation.Url(word, look) else LinkAnnotation.Clickable(word, look) { onTime(clockToMs(word)) }
                withLink(link) { append(word) }
                at = m.range.last + 1
            }
            append(text, at, text.length)
        }
    }
    SelectionContainer { Text(marked, Modifier.padding(horizontal = 24.dp, vertical = 8.dp), style = MaterialTheme.typography.bodyLarge) }
}
