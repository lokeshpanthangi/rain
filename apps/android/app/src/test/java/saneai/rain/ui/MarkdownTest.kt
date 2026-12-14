package saneai.rain.ui

import org.junit.Assert.assertEquals
import org.junit.Test

class MarkdownTest {
    @Test
    fun paragraphsHeadingsListsQuotesAndCode() {
        val text = """
            ## Your day
            Here is a plan
            that wraps.

            - one
              - nested
            2) two
            > keep lunch free
            ```
            let x = 1
            ```
            ---
            end
        """.trimIndent()
        assertEquals(
            listOf(
                Block.Heading("Your day"),
                Block.Para("Here is a plan\nthat wraps."),
                Block.Item("•", "one", 0),
                Block.Item("•", "nested", 1),
                Block.Item("2.", "two", 0),
                Block.Quote("keep lunch free"),
                Block.Code("let x = 1"),
                Block.Para("end"),
            ),
            blocks(text),
        )
    }

    @Test
    fun anUnfinishedCodeBlockStillShowsWhileStreaming() {
        assertEquals(listOf(Block.Para("Look:"), Block.Code("fn main()")), blocks("Look:\n```\nfn main()"))
    }

    @Test
    fun plainTextStaysAsWritten() {
        assertEquals(listOf(Block.Para("5 * 3 = 15, not #1")), blocks("5 * 3 = 15, not #1"))
    }
}
