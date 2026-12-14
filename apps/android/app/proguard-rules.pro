# JNA looks classes and fields up by name, and UniFFI's generated code
# registers native methods on these classes.
-keep class com.sun.jna.** { *; }
-keepclassmembers class * extends com.sun.jna.** { public *; }
-keep class uniffi.** { *; }
-dontwarn java.awt.**
