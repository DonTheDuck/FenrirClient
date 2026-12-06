// The example Fenrir mark plugin for Paper (docs/fenrir-mark.md). Build: `gradle build` (Java 21+);
// the jar lands in build/libs. Set paperVersion to the server's Paper API version.
plugins {
    java
}

val paperVersion: String by project

repositories {
    mavenCentral()
    maven("https://repo.papermc.io/repository/maven-public/")
}

dependencies {
    compileOnly("io.papermc.paper:paper-api:$paperVersion")
}

java {
    toolchain.languageVersion.set(JavaLanguageVersion.of(21))
}
