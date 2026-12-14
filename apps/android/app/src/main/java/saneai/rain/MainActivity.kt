package saneai.rain

import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import saneai.rain.ui.ChatScreen
import saneai.rain.ui.ChatsScreen
import saneai.rain.ui.MemoryScreen
import saneai.rain.ui.Rain
import saneai.rain.ui.AskFirstDialog
import saneai.rain.ui.RainTheme
import saneai.rain.ui.RoutinesScreen
import saneai.rain.ui.SettingsScreen

/** Where the person is. A chat sits over the tab it was opened from. */
sealed interface Place {
    data object Chats : Place
    data object Memory : Place
    data object Routines : Place
    data object Settings : Place
    data class Chat(val id: String, val from: Place) : Place
}

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.light(Rain.mist.toArgb(), Rain.mist.toArgb()),
            navigationBarStyle = SystemBarStyle.light(Rain.mist.toArgb(), Rain.mist.toArgb()),
        )
        super.onCreate(savedInstanceState)
        val app = application as RainApp
        handleSignIn(intent)
        setContent { RainTheme { RainScreens(app) } }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handleSignIn(intent)
    }

    /** A connection's sign-in page sent the person back: finish signing in. */
    private fun handleSignIn(intent: Intent?) {
        val data = intent?.data ?: return
        if (data.scheme != "in.saneai.rain") return
        val app = application as RainApp
        SignIns.result.value = "Finishing sign-in…"
        Thread {
            val message = runCatching { app.core.finishMcpSignIn(data.toString(), AppTools(app)) }
                .fold(
                    onSuccess = { "Signed in to ${it.name}." },
                    onFailure = { it.message ?: "Sign-in didn't finish." },
                )
            SignIns.result.value = message
        }.start()
        setIntent(Intent(intent).setData(null))
    }
}

@Composable
private fun RainScreens(app: RainApp) {
    var place by remember { mutableStateOf<Place>(Place.Chats) }
    val open: (String) -> Unit = { id -> place = Place.Chat(id, place) }

    val current = place
    BackHandler(enabled = current != Place.Chats) {
        place = if (current is Place.Chat) current.from else Place.Chats
    }

    Column(
        Modifier
            .fillMaxSize()
            .background(Rain.mist)
            .navigationBarsPadding()
            .imePadding(),
    ) {
        Box(Modifier.weight(1f)) {
            when (current) {
                Place.Chats -> ChatsScreen(app, onOpen = open)
                Place.Memory -> MemoryScreen(app)
                Place.Routines -> RoutinesScreen(app, onOpen = open)
                Place.Settings -> SettingsScreen(app)
                is Place.Chat -> ChatScreen(app, current.id, onBack = { place = current.from })
            }
        }
        if (current !is Place.Chat) {
            Tabs(current) { place = it }
        }
    }
    AskFirstDialog()
}

@Composable
private fun Tabs(current: Place, go: (Place) -> Unit) {
    HorizontalDivider(color = Rain.line)
    Row(
        Modifier
            .fillMaxWidth()
            .height(56.dp)
            .background(Rain.paper)
            .padding(horizontal = 4.dp),
    ) {
        listOf(
            Place.Chats to "Chats",
            Place.Memory to "Memory",
            Place.Routines to "Routines",
            Place.Settings to "Settings",
        ).forEach { (tab, label) ->
            val here = tab == current
            Box(Modifier.weight(1f).fillMaxHeight(), contentAlignment = Alignment.Center) {
                TextButton(onClick = { go(tab) }, modifier = Modifier.fillMaxSize()) {
                    Text(
                        label,
                        color = if (here) Rain.ink else Rain.inkSoft,
                        fontWeight = if (here) FontWeight.Medium else FontWeight.Normal,
                    )
                }
                // The current tab gets a short ink line under its name, not a colour.
                if (here) {
                    Box(
                        Modifier
                            .align(Alignment.BottomCenter)
                            .padding(bottom = 8.dp)
                            .size(width = 24.dp, height = 2.dp)
                            .background(Rain.ink, RoundedCornerShape(1.dp)),
                    )
                }
            }
        }
    }
}
