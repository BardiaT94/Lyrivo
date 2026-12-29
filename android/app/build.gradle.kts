import java.util.Properties

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
    id("org.jetbrains.kotlin.plugin.serialization")
}

// Where the key is that signs a release, and its passwords; never in git.
val signing = Properties().apply {
    val file = rootProject.file("signing.properties")
    if (file.exists()) file.inputStream().use { load(it) }
}

android {
    namespace = "io.github.bardiat94.lyrivo"
    compileSdk {
        version = release(37) { minorApiLevel = 2 }
    }
    defaultConfig {
        applicationId = "io.github.bardiat94.lyrivo"
        minSdk = 26
        targetSdk = 36
        versionCode = 2
        versionName = "0.1.0"
    }
    signingConfigs {
        if (signing.containsKey("file")) {
            create("release") {
                storeFile = file(signing.getProperty("file"))
                storePassword = signing.getProperty("password")
                keyAlias = signing.getProperty("alias")
                keyPassword = signing.getProperty("password")
            }
        }
    }
    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "keep.pro")
            signingConfig = signingConfigs.findByName("release")
            ndk { abiFilters += listOf("arm64-v8a", "armeabi-v7a") }
        }
        // Beside the real one, with the engine of the emulator as well.
        debug { applicationIdSuffix = ".debug" }
        // As fast as a release, with the made-up songs of the debug build: to measure how smooth it is.
        create("bench") {
            initWith(getByName("release"))
            applicationIdSuffix = ".bench"
            matchingFallbacks += "release"
        }
    }
    buildFeatures { compose = true }
    // The fonts and the icon are the desktop's: one copy of each in the project.
    sourceSets["main"].assets.directories.add("../../crates/app/assets")
    sourceSets["bench"].run {
        java.directories.add("src/debug/java")
        manifest.srcFile("src/debug/AndroidManifest.xml")
    }
    androidResources { ignoreAssetsPatterns.addAll(listOf("!*.ico", "!*.svg", "!16.png", "!24.png", "!32.png", "!48.png", "!64.png", "!128.png", "!512.png")) }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

dependencies {
    implementation(platform("androidx.compose:compose-bom:2026.12.00"))
    implementation("androidx.compose.foundation:foundation")
    implementation("androidx.compose.ui:ui")
    implementation("androidx.activity:activity-compose:1.13.1")
    implementation("org.jetbrains.kotlinx:kotlinx-serialization-json:1.13.0")
    testImplementation("junit:junit:4.13.2")
}
