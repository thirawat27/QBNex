//! What the setup window says.

macro_rules! texts {
    ($($key:ident: $en:literal;)*) => {
        /// A sentence of the setup window.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Key {
            $($key,)*
        }

        impl Key {
            #[cfg(test)]
            const ALL: &'static [Key] = &[$(Key::$key,)*];

            /// The sentence. `{}` stands for a value [`fill`] puts in.
            pub fn text(self) -> &'static str {
                match self {
                    $(Key::$key => $en,)*
                }
            }
        }
    };
}

texts! {
    WindowTitle: "QBNex Setup";
    UninstallTitle: "QBNex Uninstall";
    SideSetup: "Setup {}";
    SideUninstall: "Uninstall {}";
    StepOf: "Step {} of {}";
    Back: "Back";
    Next: "Next";
    Install: "Install";
    Remove: "Uninstall";
    Finish: "Finish";
    Cancel: "Cancel";
    Yes: "Yes";
    No: "No";
    Browse: "Browse...";
    Copy: "Copy";
    Copied: "Copied";
    CopyDetails: "Copy details";

    WelcomeTitle: "Install QBNex {}";
    WelcomeSub: "A BASIC compiler for QBasic and QB64 programs.";
    WelcomeCompile: "Your BASIC programs, compiled";
    WelcomeCompileBody: "Build QBasic and QB64 programs into programs of their own, or into pages that run in a web browser.";
    WelcomeUser: "Just for you, no administrator";
    WelcomeUserBody: "Setup installs QBNex for your user account only. No administrator rights are needed.";
    WelcomeRemove: "Easy to undo";
    WelcomeRemoveBody: "If Setup stops or is cancelled, everything is put back. Uninstall QBNex at any time.";
    WelcomeWhere: "Needs about {}. Installs to {}";
    NoBundleTitle: "Nothing to install";
    NoBundle: "This qbnex-setup is the installer program alone: no QBNex files are packed into it, so there is nothing to install. Use the release installer (qbnex_<version>_<system>-setup), or make one with: qbnex-setup --pack <bundle folder> --out <installer>";

    LicenseTitle: "License Agreement";
    LicenseSub: "Please read the following before continuing.";
    LicenseNote: "Component licenses are installed in the \"licenses\" folder.";
    Accept: "I accept the agreement";

    FolderTitle: "Select Destination Location";
    FolderSub: "Where should QBNex be installed?";
    FolderBody: "Setup will install QBNex into the following folder. To use a different folder, type it or click Browse.";
    SpaceRequired: "Space required";
    SpaceFree: "Space available";
    Upgrade: "QBNex {} is installed in this folder and will be replaced.";
    UpgradeUnknown: "QBNex is installed in this folder and will be replaced.";
    FolderEmpty: "Type the folder to install into.";
    FolderRelative: "The folder must be a full path, for example {}.";
    FolderIsFile: "A file with this name exists. Choose another folder.";
    FolderNoWrite: "Setup cannot write to this folder: {}";
    FolderNoSpace: "There is not enough free space on this drive.";
    FolderInUse: "The folder already exists and holds other files. A file of yours with the name of a QBNex file is kept under a new name (README.md becomes README.md.before-qbnex). Install into it anyway?";
    InstallAnyway: "Install here anyway?";
    FolderQuestionTitle: "Install into this folder?";

    TasksTitle: "Select Additional Tasks";
    TasksSub: "Which additional tasks should be performed?";
    TaskPath: "Make the qb command available in terminals (PATH)";
    TaskPathHint: "Type qb in any new terminal to compile a program.";
    TaskMenu: "Add QBNex to the applications menu";
    TaskMenuHint: "Start QBNex and read its documentation from the menu.";
    TaskDesktop: "Create a desktop shortcut";
    TaskDesktopHint: "Put a QBNex shortcut on your desktop.";
    TaskAssociate: "Add \"Compile with QBNex\" to the menu of .bas files";
    TaskAssociateHint: "Right-click a .bas file in the file manager to compile it.";

    ReadyTitle: "Ready to Install";
    ReadySub: "Setup is now ready to install QBNex on your computer.";
    ReadyFolder: "Destination folder";
    ReadyTasks: "Additional tasks";
    ReadyNoTasks: "None";

    InstallingTitle: "Installing";
    InstallingSub: "Please wait while Setup installs QBNex on your computer.";
    StepPrepare: "Set the previous version aside";
    StepExtract: "Copy the QBNex files";
    StepRegister: "Create shortcuts and settings";
    StepRemove: "Remove the QBNex files";
    StateDone: "done";
    StateNow: "in progress";
    StateWaiting: "waiting";
    Progress: "Copying files, {}";
    CancellingTitle: "Cancelling";
    Cancelling: "Setup is putting back everything it changed. This takes a moment.";
    ExitTitle: "Exit Setup?";
    ConfirmCancel: "Setup is not complete. Exit Setup now?";
    ConfirmCancelWorking: "Setup will stop and put back everything it has changed so far. Your computer will be as it was before Setup started.";

    DoneTitle: "Installation complete";
    DoneBody: "QBNex {} has been installed on your computer.";
    NextSteps: "Next steps";
    NextVersion: "Check the install in a new terminal window.";
    NextWeb: "Build a BASIC program into a page for the web browser.";
    DoneNoPath: "PATH was not changed, so the commands use the full path of the compiler.";
    OpenExamples: "Open the examples";
    OpenReadme: "Read the README";
    OpenFolder: "Open the install folder";
    FailedTitle: "Setup did not finish";
    CancelledTitle: "Setup was cancelled";
    RolledBackTitle: "Nothing was changed";
    FailedBody: "QBNex was not installed. Your computer is as it was before Setup started.";
    CancelledBody: "Setup put back everything it had changed. Your computer is as it was before Setup started.";
    WhatWentWrong: "What went wrong";

    RemoveTitle: "Uninstall QBNex";
    RemoveBody: "QBNex, its shortcuts and its PATH entry will be removed. QBNex is installed in this folder:";
    RemoveKeeps: "Files you added to the folder yourself stay where they are.";
    RemovingTitle: "Uninstalling";
    RemovingSub: "Please wait while QBNex is removed from your computer.";
    RemovedTitle: "QBNex was removed";
    RemovedBody: "QBNex was removed from your computer.";
    RemoveFailedTitle: "Uninstall did not finish";
    RemoveFailedBody: "Some of QBNex is still on your computer. Fix what is described below and run the uninstall again.";
}

/// `text` with its first `{}` replaced by `value`.
pub fn fill(text: &str, value: &str) -> String {
    text.replacen("{}", value, 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sentence_is_there_and_placeholders_are_filled() {
        for key in Key::ALL {
            assert!(!key.text().is_empty() && key.text().is_ascii(), "{key:?}");
        }
        assert_eq!(fill("a {} b {}", "x"), "a x b {}");
    }
}
