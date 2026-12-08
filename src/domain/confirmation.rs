//! Preferences for actions that ask for confirmation.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Kind {
    FileTrash,
    RemoveProjects,
    DeleteSpace,
    DeleteArchivedSpace,
    DeleteArchivedProject,
    RemoveStorePackage,
    RemoveExternalModule,
    UnsavedEditor,
    GitCheckout,
    GitDeleteBranch,
    GitDeleteRemoteBranch,
    GitBulkDeleteLocal,
    GitBulkDeleteRemote,
    GitBulkDeleteMixed,
    GitBulkPull,
    GitMerge,
    GitRebase,
    GitSwitchRebase,
    GitPullMerge,
    GitPullRebase,
    GitDeleteTag,
    GitDetach,
    GitPick,
    GitRevert,
    GitUndo,
    GitContinue,
    GitAbort,
    DockerStopContainer,
    DockerStopCompose,
    DockerRestartContainer,
    DockerRestartCompose,
    DockerPauseContainer,
    DockerRemoveContainer,
    DockerRemoveRunningContainer,
    DockerRemoveCompose,
    DockerRemoveImage,
    DockerRemoveVolume,
    DockerRemoveNetwork,
    DockerRemoveRegistry,
    DockerPullRegistryImage,
    DockerPublishRegistryImage,
    DeploymentDiscard,
    DeploymentReplaceDownload,
    KubernetesRestart,
    KubernetesImage,
    KubernetesScale,
    KubernetesForward,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Unsaved {
    Save,
    Discard,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Preferences {
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub skipped: BTreeSet<Kind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unsaved: Option<Unsaved>,
}

impl Preferences {
    pub(crate) fn is_empty(&self) -> bool {
        self.skipped.is_empty() && self.unsaved.is_none()
    }
}

#[derive(Debug, Clone)]
pub(crate) enum Choice<M> {
    Remember(Kind, bool),
    Accept(Kind, Box<M>),
    Reset,
}

impl<M> Choice<M> {
    pub(crate) fn map<N>(self, convert: impl FnOnce(M) -> N) -> Choice<N> {
        match self {
            Self::Remember(kind, remember) => Choice::Remember(kind, remember),
            Self::Accept(kind, message) => Choice::Accept(kind, Box::new(convert(*message))),
            Self::Reset => Choice::Reset,
        }
    }
}
