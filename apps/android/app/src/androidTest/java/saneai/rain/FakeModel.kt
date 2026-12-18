package saneai.rain

import org.json.JSONArray
import org.json.JSONObject
import java.io.BufferedInputStream
import java.io.OutputStream
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import java.time.LocalDate
import kotlin.concurrent.thread

/**
 * A stand-in for an OpenAI-compatible server on 127.0.0.1, so the tests can
 * drive real replies through the core: streamed Markdown, a reminder the
 * model sets with its tool, and a routine that needs the person's yes.
 * Replies stream in small chunks with short pauses, like a real model.
 */
class FakeModel : AutoCloseable {
    private val server = ServerSocket(0, 16, InetAddress.getByName("127.0.0.1"))
    val address: String get() = "http://127.0.0.1:${server.localPort}/v1"

    @Volatile private var open = true

    init {
        thread(isDaemon = true, name = "fake-model") {
            while (open) {
                val socket = runCatching { server.accept() }.getOrNull() ?: break
                thread(isDaemon = true) { runCatching { serve(socket) }; runCatching { socket.close() } }
            }
        }
    }

    override fun close() {
        open = false
        server.close()
    }

    private fun serve(socket: Socket) {
        val input = BufferedInputStream(socket.getInputStream())
        val head = StringBuilder()
        while (!head.endsWith("\r\n\r\n")) {
            val b = input.read()
            if (b < 0) return
            head.append(b.toChar())
        }
        val length = Regex("(?i)content-length:\\s*(\\d+)").find(head)?.groupValues?.get(1)?.toInt() ?: 0
        val bytes = ByteArray(length)
        var read = 0
        while (read < length) {
            val n = input.read(bytes, read, length - read)
            if (n < 0) break
            read += n
        }
        val body = JSONObject(String(bytes, Charsets.UTF_8))
        val stream = body.optBoolean("stream", false)
        val out = socket.getOutputStream()
        val (text, call) = answer(body.getJSONArray("messages"))
        if (stream) streamed(out, text, call) else whole(out, text, call)
    }

    /** The newest user turn of every call, in order: what the model was asked. */
    val heard = java.util.concurrent.CopyOnWriteArrayList<String>()

    /** What to say, and maybe one tool call, for the conversation so far. */
    private fun answer(messages: JSONArray): Pair<String, Pair<String, JSONObject>?> {
        val last = messages.getJSONObject(messages.length() - 1)
        val said = (0 until messages.length()).map { messages.getJSONObject(it) }
            .lastOrNull { it.optString("role") == "user" }?.optString("content").orEmpty().lowercase()
        heard += said
        // Mira woke on her own: answer the first reason in her note, like a
        // friend would; a heartbeat with nothing due stays quiet.
        if (said.contains("you woke up on your own")) {
            val raw = (0 until messages.length()).map { messages.getJSONObject(it) }
                .last { it.optString("role") == "user" }.optString("content")
            return woke(raw) to null
        }
        // A scheduled task's run: a parcel check has news, a water check asks
        // to add a nudge (which needs a yes), anything else has nothing to say.
        if (said.contains("routine that runs")) {
            if (last.optString("role") == "tool") {
                return if (last.optString("content").contains("said no", ignoreCase = true)) "" to null
                else "I added a daily water nudge for you." to null
            }
            return when {
                said.contains("parcel") -> "Your parcel shipped this morning and arrives tomorrow." to null
                said.contains("water") -> "" to ("add_routine" to JSONObject()
                    .put("title", "Drink water")
                    .put("prompt", "Drink a glass of water")
                    .put("every_minutes", 1440))
                else -> "" to null
            }
        }
        if (last.optString("role") == "tool") {
            val result = last.optString("content")
            return when {
                result.contains("said no", ignoreCase = true) -> "Okay, I won't add it." to null
                said.contains("png") -> "I made **Test card.png** and attached it." to null
                said.contains("pdf") -> "Here are your tasks in **Tasks.pdf**, attached." to null
                said.contains("routine") -> "Done. **Morning news** will run every day, and I'll let you know when it's ready." to null
                else -> "Done. I'll remind you **tomorrow at 9:00** to call the bank." to null
            }
        }
        return when {
            said.contains("reply with the word ok") -> "OK" to null
            said.contains("png") -> "" to ("make_image" to JSONObject()
                .put("title", "Test card")
                .put("svg", "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 240 120'><rect width='240' height='120' fill='#9fd36a'/><text x='20' y='70' font-size='28'>RAIN test</text></svg>"))
            said.contains("pdf") -> "" to ("make_document" to JSONObject()
                .put("kind", "pdf")
                .put("title", "Tasks")
                .put("content", "# Tasks\n\n- Pay the electricity bill\n- Call the bank"))
            said.contains("take your time") -> SLOW to null
            said.contains("remind") -> "" to ("set_reminder" to JSONObject()
                .put("text", "Call the bank")
                .put("at", "${LocalDate.now().plusDays(1)} 09:00"))
            said.contains("routine") -> "" to ("add_routine" to JSONObject()
                .put("title", "Morning news")
                .put("prompt", "Give me three headlines")
                .put("every_minutes", 1440))
            said.contains("plan my day") -> PLAN to null
            else -> "Sure. Here is what I can do:\n\n- Keep **notes** for you\n- Set reminders\n- Run routines" to null
        }
    }

    /** What Mira says when she wakes, from the reasons in her note. */
    private fun woke(note: String): String {
        val why = note.substringAfter("Why you woke:").substringBefore("\n\n")
        Regex("Its words: \"(.+?)\"").find(why)?.let {
            return "Hey, it's time to ${it.groupValues[1].replaceFirstChar { c -> c.lowercase() }}. You asked me to tell you now."
        }
        Regex("\"(.+?)\" (?:starts|is due) at (.+?), in about").find(why)?.let {
            return "Time to get going: ${it.groupValues[1]} starts at ${it.groupValues[2]}. Grab your water bottle on the way out."
        }
        if (why.contains("It's lunch time")) return "Buddy, it's lunch time. Did you eat yet?"
        if (why.contains("It's dinner time")) return "Dinner time. Have you eaten, or still at your desk?"
        if (why.contains("morning message")) return "Good morning! Gym at 7, then a quiet day."
        if (why.contains("They travel soon")) return "You travel tomorrow. Ticket, ID and charger packed?"
        return "[[quiet]]"
    }

    private fun whole(out: OutputStream, text: String, call: Pair<String, JSONObject>?) {
        val message = JSONObject().put("role", "assistant").put("content", text)
        if (call != null) message.put("tool_calls", JSONArray().put(toolCall(call)))
        val json = JSONObject()
            .put("model", "fake")
            .put("choices", JSONArray().put(JSONObject().put("index", 0).put("message", message)
                .put("finish_reason", if (call != null) "tool_calls" else "stop")))
            .put("usage", JSONObject().put("prompt_tokens", 10).put("completion_tokens", 5))
            .toString().toByteArray()
        out.write("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: ${json.size}\r\nConnection: close\r\n\r\n".toByteArray())
        out.write(json)
        out.flush()
    }

    private fun streamed(out: OutputStream, text: String, call: Pair<String, JSONObject>?) {
        out.write("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n".toByteArray())
        fun event(json: JSONObject) {
            val data = "data: $json\n\n".toByteArray()
            out.write("${Integer.toHexString(data.size)}\r\n".toByteArray())
            out.write(data)
            out.write("\r\n".toByteArray())
            out.flush()
        }
        fun delta(d: JSONObject, finish: String? = null) = JSONObject().put("model", "fake").put(
            "choices",
            JSONArray().put(JSONObject().put("index", 0).put("delta", d).apply { if (finish != null) put("finish_reason", finish) }),
        )
        // A few words at a time.
        text.split(Regex("(?<= )")).chunked(3).forEach { words ->
            event(delta(JSONObject().put("content", words.joinToString(""))))
            Thread.sleep(40)
        }
        if (call != null) {
            event(delta(JSONObject().put("tool_calls", JSONArray().put(toolCall(call).put("index", 0)))))
        }
        event(delta(JSONObject(), if (call != null) "tool_calls" else "stop"))
        event(JSONObject().put("model", "fake").put("choices", JSONArray())
            .put("usage", JSONObject().put("prompt_tokens", 10).put("completion_tokens", 5)))
        val done = "data: [DONE]\n\n".toByteArray()
        out.write("${Integer.toHexString(done.size)}\r\n".toByteArray())
        out.write(done)
        out.write("\r\n0\r\n\r\n".toByteArray())
        out.flush()
    }

    private var calls = 0

    private fun toolCall(call: Pair<String, JSONObject>) = JSONObject()
        .put("id", "call_${++calls}")
        .put("type", "function")
        .put("function", JSONObject().put("name", call.first).put("arguments", call.second.toString()))

    companion object {
        /** A long reply, about 10 seconds, so the test can open another chat while it's written. */
        val SLOW = "Slow start. " + List(380) { "still writing" }.joinToString(" ") + ". Slow reply finished."

        val PLAN = """
            ## Your day

            Here's a calm plan with **three** blocks:

            1. **Morning:** deep work on the deck
            2. **Afternoon:** calls, then email
            3. *Evening:* a walk, and `no screens` after 9

            > Keep lunch free, you said Fridays are heavy.

            More at [saneai.in](https://saneai.in).
        """.trimIndent()
    }
}
