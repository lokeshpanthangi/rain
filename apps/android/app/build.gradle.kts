plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

// A fixed release key comes from the environment (GitHub secrets in CI).
// Without one, release builds are signed with the debug key so they still
// install; such builds can't update an install signed with another key.
val releaseStore: String? = System.getenv("RAIN_KEYSTORE_PATH")

// Google sends its sign-in back to "com.googleusercontent.apps.<client id
// start>", so the app must claim that scheme. The client ID lives in the
// core's apps.json; without one, a scheme nobody uses stands in.
val googleScheme: String = run {
    val json = rootProject.file("../../crates/rain-core/apps.json")
    val id = if (json.exists()) {
        Regex("\"google_client_id\"\\s*:\\s*\"([^\"]*)\"").find(json.readText())?.groupValues?.get(1).orEmpty()
    } else ""
    val prefix = id.removeSuffix(".apps.googleusercontent.com").trim()
    if (prefix.isEmpty()) "in.saneai.rain.google" else "com.googleusercontent.apps.$prefix"
}

android {
    namespace = "saneai.rain"
    compileSdk = 36

    defaultConfig {
        applicationId = "in.saneai.rain"
        minSdk = 26
        targetSdk = 36
        versionCode = (System.getenv("RAIN_VERSION_CODE") ?: "1").toInt()
        versionName = "1.2.11-beta" // One new number for every release to saneai.in (Nani, Dec 16). The release report names it.
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        manifestPlaceholders["googleScheme"] = googleScheme
        ndk {
            // The download on the site carries phone chips only (set by CI);
            // test builds keep x86_64 for the emulator.
            abiFilters += (System.getenv("RAIN_ABIS") ?: "arm64-v8a,armeabi-v7a,x86_64").split(",")
        }
    }

    // Two builds of the same app. "site" is the download on saneai.in: it
    // doesn't read texts, because Play Protect blocks any app from a web
    // download that asks to. "full" reads texts, but only once the person has
    // made RAIN their default assistant (what Google Play allows); it's kept
    // for a later Play Store release and for the owner's own phone.
    flavorDimensions += "channel"
    productFlavors {
        create("site") {
            dimension = "channel"
            buildConfigField("boolean", "READS_TEXTS", "false")
        }
        create("full") {
            dimension = "channel"
            buildConfigField("boolean", "READS_TEXTS", "true")
        }
    }

    signingConfigs {
        if (releaseStore != null) {
            create("release") {
                storeFile = file(releaseStore)
                storePassword = System.getenv("RAIN_KEYSTORE_PASSWORD")
                keyAlias = System.getenv("RAIN_KEY_ALIAS")
                keyPassword = System.getenv("RAIN_KEY_PASSWORD")
            }
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            signingConfig = signingConfigs.findByName("release") ?: signingConfigs.getByName("debug")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    buildFeatures {
        compose = true
        buildConfig = true
    }
    lint {
        // Lint runs as its own CI step; don't let it block the APK.
        checkReleaseBuilds = false
    }
    packaging {
        jniLibs {
            // Smaller install: the libraries stay compressed in the APK.
            useLegacyPackaging = true
        }
    }
}

kotlin {
    jvmToolchain(17)
}

dependencies {
    val composeBom = platform("androidx.compose:compose-bom:2025.08.00")
    implementation(composeBom)
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.foundation:foundation")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.activity:activity-compose:1.10.1")
    implementation("androidx.core:core-ktx:1.16.0")
    implementation("androidx.exifinterface:exifinterface:1.4.1")
    // Lets the browser add RAIN's start-of-page script before a page's own.
    implementation("androidx.webkit:webkit:1.12.1")
    // Reads the text in photos and scanned pages on the phone; the model comes with Google Play services.
    implementation("com.google.android.gms:play-services-mlkit-text-recognition:19.0.1")
    implementation("com.google.android.gms:play-services-auth-api-phone:18.2.0")
    // Where the phone is, for routes, and the circles round places that to-dos need.
    implementation("com.google.android.gms:play-services-location:21.4.0")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.9.2")
    implementation("androidx.work:work-runtime-ktx:2.10.2")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.10.2")
    // UniFFI's Kotlin bindings call the Rust library through JNA.
    implementation("net.java.dev.jna:jna:5.17.0@aar")
    // Gemini Nano on the phone, through ML Kit's Prompt API.
    implementation("com.google.mlkit:genai-prompt:1.0.0-alpha1")

    // The UI walk-through on an emulator (androidTest) and plain unit tests.
    androidTestImplementation(composeBom)
    androidTestImplementation("androidx.compose.ui:ui-test-junit4")
    debugImplementation("androidx.compose.ui:ui-test-manifest")
    androidTestImplementation("androidx.test.ext:junit:1.2.1")
    androidTestImplementation("androidx.test:runner:1.6.2")
    androidTestImplementation("androidx.test:rules:1.6.1")
    testImplementation("junit:junit:4.13.2")
}
