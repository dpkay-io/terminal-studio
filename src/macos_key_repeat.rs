//! A held key repeats, as in every terminal. macOS would open its accent
//! menu instead while an input method may listen to the keyboard, and what
//! is picked there never reaches a window that isn't built on AppKit's own
//! text fields.

use crate::macos_objc::{class, message, ns_string, release, selector, send, Object, Selector};

type DictionaryWithObject = unsafe extern "C" fn(Object, Selector, Object, Object) -> Object;
type NumberWithBool = unsafe extern "C" fn(Object, Selector, i8) -> Object;
type RegisterDefaults = unsafe extern "C" fn(Object, Selector, Object);

/// The default AppKit reads: whether holding a key opens the accent menu.
const PRESS_AND_HOLD: &str = "ApplePressAndHoldEnabled";

/// Registers the app's own default. The user's choice (`defaults write`)
/// still wins.
pub fn install() {
    // SAFETY: Foundation's documented methods with matching signatures, on
    // classes checked for nil; the dictionary and number are autoreleased,
    // and the key is released once the dictionary holds it.
    unsafe {
        let numbers = class(b"NSNumber\0");
        let dictionaries = class(b"NSDictionary\0");
        let defaults = send(class(b"NSUserDefaults\0"), b"standardUserDefaults\0");
        let key = ns_string(PRESS_AND_HOLD);
        if numbers.is_null() || dictionaries.is_null() || defaults.is_null() || key.is_null() {
            log::warn!("could not turn the accent menu off: held keys may not repeat");
            return;
        }
        let off = message::<NumberWithBool>()(numbers, selector(b"numberWithBool:\0"), 0);
        let settings = message::<DictionaryWithObject>()(
            dictionaries,
            selector(b"dictionaryWithObject:forKey:\0"),
            off,
            key,
        );
        message::<RegisterDefaults>()(defaults, selector(b"registerDefaults:\0"), settings);
        release(key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_accent_menu_is_off_once_installed() {
        type ObjectForKey = unsafe extern "C" fn(Object, Selector, Object) -> Object;
        type BoolValue = unsafe extern "C" fn(Object, Selector) -> i8;
        install();
        let key = ns_string(PRESS_AND_HOLD);
        // SAFETY: documented Foundation methods with matching signatures;
        // `boolValue` is only sent to a value that is there.
        unsafe {
            let defaults = send(class(b"NSUserDefaults\0"), b"standardUserDefaults\0");
            // The registered defaults alone: this Mac's own setting may differ.
            let domain = ns_string("NSRegistrationDomain");
            let registered =
                message::<ObjectForKey>()(defaults, selector(b"volatileDomainForName:\0"), domain);
            assert!(!registered.is_null());
            let value = message::<ObjectForKey>()(registered, selector(b"objectForKey:\0"), key);
            assert!(!value.is_null());
            assert_eq!(message::<BoolValue>()(value, selector(b"boolValue\0")), 0);
            release(domain);
            release(key);
        }
    }
}
