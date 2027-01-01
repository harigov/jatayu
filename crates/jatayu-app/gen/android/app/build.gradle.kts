import java.util.Properties

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("rust")
}

val tauriProperties = Properties().apply {
    val propFile = file("tauri.properties")
    if (propFile.exists()) {
        propFile.inputStream().use { load(it) }
    }
}

// Push on Android goes through Firebase Cloud Messaging. Firebase is set up
// here from four values (an environment variable or a Gradle property each)
// instead of a google-services.json, which would have to be kept in the
// repository. With all four the app gets the string resources Firebase's
// auto-initialisation reads; with any missing it gets none, and the app
// builds and runs with no push.
fun firebase(name: String): String? =
    (findProperty(name) as String? ?: System.getenv(name))?.trim()?.takeIf { it.isNotEmpty() }

val firebaseAppId = firebase("JATAYU_FIREBASE_APP_ID")
val firebaseApiKey = firebase("JATAYU_FIREBASE_API_KEY")
val firebaseProjectId = firebase("JATAYU_FIREBASE_PROJECT_ID")
val firebaseSenderId = firebase("JATAYU_FIREBASE_SENDER_ID")

android {
    compileSdk = 36
    namespace = "app.jatayu.Jatayu"
    defaultConfig {
        manifestPlaceholders["usesCleartextTraffic"] = "false"
        applicationId = "app.jatayu.Jatayu"
        // Android 8.0: AAudio, which the microphone and speaker are opened
        // through (cpal), is not there before it.
        minSdk = 26
        targetSdk = 36
        versionCode = tauriProperties.getProperty("tauri.android.versionCode", "1").toInt()
        versionName = tauriProperties.getProperty("tauri.android.versionName", "1.0")
        if (firebaseAppId != null && firebaseApiKey != null && firebaseProjectId != null && firebaseSenderId != null) {
            resValue("string", "google_app_id", firebaseAppId)
            resValue("string", "google_api_key", firebaseApiKey)
            resValue("string", "project_id", firebaseProjectId)
            resValue("string", "gcm_defaultSenderId", firebaseSenderId)
        }
    }
    buildTypes {
        getByName("debug") {
            manifestPlaceholders["usesCleartextTraffic"] = "true"
            isDebuggable = true
            isJniDebuggable = true
            isMinifyEnabled = false
            packaging {                jniLibs.keepDebugSymbols.add("*/arm64-v8a/*.so")
                jniLibs.keepDebugSymbols.add("*/armeabi-v7a/*.so")
                jniLibs.keepDebugSymbols.add("*/x86/*.so")
                jniLibs.keepDebugSymbols.add("*/x86_64/*.so")
            }
        }
        getByName("release") {
            isMinifyEnabled = true
            proguardFiles(
                *fileTree(".") { include("**/*.pro") }
                    .plus(getDefaultProguardFile("proguard-android-optimize.txt"))
                    .toList().toTypedArray()
            )
        }
    }
    kotlinOptions {
        jvmTarget = "1.8"
    }
    buildFeatures {
        buildConfig = true
        // The Firebase values above are generated string resources.
        resValues = true
    }
}

rust {
    rootDirRel = "../../../"
}

dependencies {
    implementation("androidx.webkit:webkit:1.14.0")
    implementation("androidx.appcompat:appcompat:1.7.1")
    implementation("androidx.activity:activity-ktx:1.10.1")
    implementation("com.google.android.material:material:1.12.0")
    implementation("androidx.lifecycle:lifecycle-process:2.10.0")
    constraints {
        // Tauri asks for 2.15.3, which has known holes (GHSA-j3rv-43j4-c7qm
        // among them). 2.18 is the nearest line to it that is still mended,
        // and supports Android 8.0. Nothing in CI looks for holes in what
        // Gradle brings. Goes when Tauri asks for 2.18.11 or newer.
        implementation("com.fasterxml.jackson.core:jackson-databind:2.18.13")
    }
    testImplementation("junit:junit:4.13.2")
    androidTestImplementation("androidx.test.ext:junit:1.1.4")
    androidTestImplementation("androidx.test.espresso:espresso-core:3.5.0")
}

apply(from = "tauri.build.gradle.kts")