package saneai.rain.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp

/** A space's colour: the fill of your messages there, the ink on it, and a dot for pickers. */
class SpaceShade(val bubble: Color, val ink: Color, val dot: Color)

/**
 * The space colours, light and dark. Warm and green only, never blue or
 * violet. Names match the core's list; an unknown name falls back to plain.
 */
private val LIGHT = mapOf(
    "leaf" to SpaceShade(Color(0xFFDDEFC9), Color(0xFF161814), Color(0xFF9FD36A)),
    "moss" to SpaceShade(Color(0xFFD5E0CC), Color(0xFF161814), Color(0xFF6F8F55)),
    "sand" to SpaceShade(Color(0xFFEFE5CF), Color(0xFF161814), Color(0xFFC9AE74)),
    "amber" to SpaceShade(Color(0xFFF6DDBB), Color(0xFF161814), Color(0xFFE09A3E)),
    "clay" to SpaceShade(Color(0xFFEDD3C3), Color(0xFF161814), Color(0xFFC07752)),
    "rose" to SpaceShade(Color(0xFFF2D7D4), Color(0xFF161814), Color(0xFFD08A84)),
    "stone" to SpaceShade(Color(0xFFDCDDD7), Color(0xFF161814), Color(0xFF8A8E85)),
)

private val DARK = mapOf(
    "leaf" to SpaceShade(Color(0xFF2F4020), Color(0xFFEEF5E6), Color(0xFF9FD36A)),
    "moss" to SpaceShade(Color(0xFF2C3627), Color(0xFFEBEFE6), Color(0xFF8FAE74)),
    "sand" to SpaceShade(Color(0xFF3B3424), Color(0xFFF3EEE2), Color(0xFFD9C08A)),
    "amber" to SpaceShade(Color(0xFF45321A), Color(0xFFF7EBDA), Color(0xFFE8A955)),
    "clay" to SpaceShade(Color(0xFF412B21), Color(0xFFF5E7DF), Color(0xFFD08B66)),
    "rose" to SpaceShade(Color(0xFF432C2A), Color(0xFFF6E8E6), Color(0xFFDDA09A)),
    "stone" to SpaceShade(Color(0xFF34362F), Color(0xFFE9EBE6), Color(0xFFA6AAA0)),
)

/** Plain words for each colour, for the picker and screen readers. */
val SpaceColorNames = mapOf(
    "leaf" to "Leaf", "moss" to "Moss", "sand" to "Sand", "amber" to "Amber",
    "clay" to "Clay", "rose" to "Rose", "stone" to "Stone",
)

@Composable
@ReadOnlyComposable
fun spaceShade(name: String?): SpaceShade? = name?.let { (if (Rain.c.isDark) DARK else LIGHT)[it] }

/** Plain, then each colour, as dots to tap; the picked one has a ring. */
@OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
@Composable
fun SpaceSwatches(selected: String?, onPick: (String?) -> Unit) {
    androidx.compose.foundation.layout.FlowRow(
        horizontalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(10.dp),
        verticalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(10.dp),
    ) {
        (listOf<String?>(null) + SpaceColorNames.keys).forEach { key ->
            val here = key == selected
            val fill = spaceShade(key)?.dot ?: Rain.s3
            androidx.compose.foundation.layout.Box(
                Modifier
                    .size(40.dp)
                    .clip(CircleShape)
                    .border(if (here) 2.5.dp else 1.dp, if (here) Rain.ink else Rain.line, CircleShape)
                    .padding(if (here) 5.dp else 0.dp)
                    .clip(CircleShape)
                    .background(fill)
                    .clickable(role = androidx.compose.ui.semantics.Role.RadioButton) { onPick(key) }
                    .semantics {
                        contentDescription = (key?.let { SpaceColorNames[it] } ?: "Plain") + if (here) ", picked" else ""
                    },
            )
        }
    }
}
