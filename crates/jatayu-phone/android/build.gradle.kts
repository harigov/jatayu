// The plugin's Android library. tauri-build finds it through the crate's
// `links` key and adds it to the app's Gradle build as a module of its own
// (`gen/android/tauri.settings.gradle`), so this file is all the build there
// is for it; `:tauri-android` is Tauri's own library, copied into
// `.tauri/tauri-api` by the crate's build script.
//
// Versions follow the app module (`crates/jatayu-app/gen/android`): AGP
// 8.11 and the Kotlin Gradle plugin 1.9.25, compileSdk 36, minSdk 26.
// Health Connect stays at 1.1.0 -- 1.2 needs compileSdk 37 and AGP 9.1.
// WorkManager wakes the app's process for the short passes behind the app
// (`Background.kt`); the work itself, and all talk with the computer, is
// Rust's.

plugins {
    id("com.android.library")
    id("org.jetbrains.kotlin.android")
}

android {
    namespace = "app.jatayu.phone"
    compileSdk = 36

    defaultConfig {
        minSdk = 26
        consumerProguardFiles("consumer-rules.pro")
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_1_8
        targetCompatibility = JavaVersion.VERSION_1_8
    }
    kotlinOptions {
        jvmTarget = "1.8"
    }
    testOptions {
        // `Limits` and `Usage` are tested on the JVM, where android.jar is
        // only stubs; nothing they test calls into it, and what does
        // (logging, say) answers a default rather than throwing.
        unitTests.isReturnDefaultValues = true
    }
}

dependencies {
    implementation(project(":tauri-android"))
    // Tauri's Plugin and Invoke name Jackson's types in their signatures
    // (the plugin itself never uses them); tauri-android brings Jackson at
    // run time, so it is needed here only to compile against them.
    compileOnly("com.fasterxml.jackson.core:jackson-databind")
    constraints {
        // Tauri asks for 2.15.3, which has known holes (GHSA-j3rv-43j4-c7qm
        // among them). 2.18 is the nearest line to it that is still mended,
        // and supports Android 8.0. The app takes this version from here too.
        // Nothing in CI looks for holes in what Gradle brings. Goes when
        // Tauri asks for 2.18.11 or newer.
        implementation("com.fasterxml.jackson.core:jackson-databind:2.18.13")
    }
    implementation("androidx.core:core-ktx:1.13.1")
    implementation("androidx.appcompat:appcompat:1.7.1")
    // The proxy, the profile and the document-start script of the WebView
    // that reads a site (`Reader`); the same version the app module uses.
    implementation("androidx.webkit:webkit:1.14.0")
    // ComponentActivity, the back callback and ActivityResult; the same
    // version the app module uses.
    implementation("androidx.activity:activity:1.10.1")
    // The app lock's prompt (fingerprint, face or the screen lock); 1.1.0 is
    // the stable line, and the one that takes BIOMETRIC_WEAK or
    // DEVICE_CREDENTIAL on every API level. FragmentActivity comes with
    // appcompat above.
    implementation("androidx.biometric:biometric:1.1.0")
    implementation("androidx.health.connect:connect-client:1.1.0")
    // Scanning the code a computer shows to connect to it: the scanner's
    // screen comes from Google Play services, so the app needs no camera
    // permission.
    implementation("com.google.android.gms:play-services-code-scanner:16.1.0")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.7.3")
    // The phone's own audio player (`AudioPlayer`, `PlayerService`): ExoPlayer,
    // and the media session the lock screen and headsets talk to. 1.8.0 builds
    // against compileSdk 36.
    implementation("androidx.media3:media3-exoplayer:1.8.0")
    implementation("androidx.media3:media3-session:1.8.0")
    // The passes behind the app (`BackgroundWorker`).
    implementation("androidx.work:work-runtime-ktx:2.10.1")
    // The app coming to the front and leaving it (`PhonePlugin.lifecycle`);
    // the same version the app module uses.
    implementation("androidx.lifecycle:lifecycle-process:2.10.0")
    // Push: Firebase Cloud Messaging data messages, which carry what the
    // computer sealed for this phone (PushService). Firebase starts only
    // when the app build is given a project (gen/android/app/build.gradle.kts).
    implementation("com.google.firebase:firebase-messaging:24.1.0")
    // The keyboard's pinned HTTPS and dictation WebSocket client.
    implementation("com.squareup.okhttp3:okhttp:4.12.0")
    testImplementation("junit:junit:4.13.2")
    // Android's org.json is a stub under JVM tests; the limits arrive as
    // JSON, so the tests need the real thing.
    testImplementation("org.json:json:20260719")
    // `SpeechDeviceTest`, on a phone or an emulator.
    androidTestImplementation("androidx.test:runner:1.6.2")
    androidTestImplementation("androidx.test:rules:1.6.1")
    androidTestImplementation("androidx.test.ext:junit:1.2.1")
}
