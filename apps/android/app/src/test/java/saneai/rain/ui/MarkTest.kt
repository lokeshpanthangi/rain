package saneai.rain.ui

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class MarkTest {
    @Test
    fun eachMoodShowsItsOwnEyes() {
        val eyes = Mood.entries.associateWith { markFrame(it, 0, still = true).eyes }
        assertEquals(Eyes.Ready, eyes[Mood.Ready])
        assertEquals(Eyes.Ready, eyes[Mood.Opening])
        assertEquals(Eyes.Listen, eyes[Mood.Listening])
        assertEquals(Eyes.Think, eyes[Mood.Thinking])
        assertEquals(Eyes.Work, eyes[Mood.Working])
        assertEquals(Eyes.Listen, eyes[Mood.Waiting])
        assertEquals(Eyes.Smile, eyes[Mood.Done])
        assertEquals(Eyes.Sad, eyes[Mood.Couldnt])
        assertEquals(Eyes.Sleep, eyes[Mood.Quiet])
    }

    @Test
    fun stillMarksDoNotMove() {
        for (mood in Mood.entries) {
            val a = markFrame(mood, 0, still = true)
            val b = markFrame(mood, 2345, still = true)
            assertEquals(mood.name, a, b)
            assertEquals(mood.name, 1f, a.grow)
            assertEquals(mood.name, 1f, a.eyesOpen)
        }
    }

    @Test
    fun openingGrowsFromNothingAndSettles() {
        assertEquals(0f, markFrame(Mood.Opening, 0).grow, 0.001f)
        val peak = (0..1000 step 10).maxOf { markFrame(Mood.Opening, it.toLong()).grow }
        assertTrue("overshoots", peak > 1.1f)
        assertEquals(1f, markFrame(Mood.Opening, 1000).grow, 0.001f)
        assertEquals(1f, markFrame(Mood.Opening, 5000).grow, 0.001f)
    }

    @Test
    fun readyBlinksNowAndThen() {
        val open = (0 until 4200 step 10).map { markFrame(Mood.Ready, it.toLong()).eyesOpen }
        assertTrue(open.min() < 0.2f)
        assertTrue(open.count { it == 1f } > 380)
    }

    @Test
    fun doneHopsOnceAndCouldntShakesThenRests() {
        val hop = (0..1200 step 10).minOf { markFrame(Mood.Done, it.toLong()).dy }
        assertTrue(hop < -10f)
        assertEquals(0f, markFrame(Mood.Done, 3000).dy, 0.001f)
        val shake = (0..600 step 5).maxOf { kotlin.math.abs(markFrame(Mood.Couldnt, it.toLong()).dx) }
        assertTrue(shake > 3f)
        assertEquals(0f, markFrame(Mood.Couldnt, 2000).dx, 0.001f)
    }

    @Test
    fun waitingSendsOutTwoFadingRings() {
        val f = markFrame(Mood.Waiting, 400)
        assertEquals(2, f.rings.size)
        f.rings.forEach { (scale, alpha) ->
            assertTrue(scale in 1f..1.32f)
            assertTrue(alpha in 0f..0.85f)
        }
    }
}
