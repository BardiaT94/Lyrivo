plugins {
    id("org.jetbrains.kotlin.multiplatform")
    id("com.android.kotlin.multiplatform.library")
    id("org.jetbrains.compose")
    id("org.jetbrains.kotlin.plugin.compose")
    id("org.jetbrains.kotlin.plugin.serialization")
}

kotlin {
    android {
        namespace = "io.github.bardiat94.lyrivo.shared"
        compileSdk { version = release(37) { minorApiLevel = 2 } }
        minSdk = 26
        withHostTest {}
    }
    listOf(iosArm64(), iosSimulatorArm64()).forEach {
        it.binaries.framework {
            baseName = "Screens"
            isStatic = true
        }
    }
    // Going back with a finger from the edge.
    compilerOptions {
        optIn.add("androidx.compose.ui.ExperimentalComposeUiApi")
        freeCompilerArgs.add("-Xexpect-actual-classes")
    }
    sourceSets {
        commonMain.dependencies {
            api("org.jetbrains.compose.foundation:foundation:1.13.0")
            api("org.jetbrains.compose.ui:ui:1.13.0")
            implementation("org.jetbrains.compose.ui:ui-backhandler:1.13.0")
            api("org.jetbrains.androidx.lifecycle:lifecycle-runtime-compose:2.11.0")
            api("org.jetbrains.kotlinx:kotlinx-serialization-json:1.13.0")
            api("org.jetbrains.kotlinx:kotlinx-datetime:0.9.1")
        }
        androidMain.dependencies { implementation("androidx.core:core-ktx:1.20.0") }
        commonTest.dependencies { implementation(kotlin("test")) }
    }
}
