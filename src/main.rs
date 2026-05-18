mod session;

use clap::{CommandFactory, Parser, Subcommand, ValueHint};

const BASH_COMPLETION: &str = r#"_dev() {
    local cur prev
    COMPREPLY=()
    cur="${COMP_WORDS[COMP_CWORD]}"
    prev="${COMP_WORDS[COMP_CWORD-1]}"

    case "${prev}" in
        dev)
            COMPREPLY=( $(compgen -W "ls rm kill completions" -- "${cur}") )
            COMPREPLY+=( $(compgen -d -- "${cur}") )
            COMPREPLY+=( $(compgen -f -- "${cur}") )
            ;;
        rm|kill)
            local sessions=$(dev --_session-names 2>/dev/null)
            COMPREPLY=( $(compgen -W "${sessions}" -- "${cur}") )
            ;;
        completions)
            COMPREPLY=( $(compgen -W "bash zsh fish" -- "${cur}") )
            ;;
        -n)
            COMPREPLY+=( $(compgen -d -- "${cur}") )
            COMPREPLY+=( $(compgen -f -- "${cur}") )
            ;;
        *)
            COMPREPLY=( $(compgen -W "ls rm kill completions" -- "${cur}") )
            COMPREPLY+=( $(compgen -d -- "${cur}") )
            COMPREPLY+=( $(compgen -f -- "${cur}") )
            ;;
    esac
}

complete -F _dev dev
"#;

const ZSH_COMPLETION: &str = r#"#compdef dev

_dev() {
    case $words[2] in
        rm|kill)
            (( CURRENT == 3 )) || return
            local -a sessions
            sessions=(${(f)"$(dev --_session-names 2>/dev/null)"})
            compadd -a sessions
            ;;
        completions)
            (( CURRENT == 3 )) || return
            compadd bash zsh fish
            ;;
        ls|--list)
            ;;
        -n)
            _files
            ;;
        -*)
            ;;
        *)
            _files
            compadd -a -- ls rm kill completions
            ;;
    esac
}

_dev "$@"
"#;

const FISH_COMPLETION: &str = r#"complete -c dev -f

complete -c dev -n 'not __fish_seen_subcommand_from rm completions ls' -a ls -d 'List dev sessions'
complete -c dev -n 'not __fish_seen_subcommand_from rm completions ls' -a rm -d 'Kill a dev session'
complete -c dev -n 'not __fish_seen_subcommand_from rm completions ls' -a completions -d 'Generate shell completion'

complete -c dev -s n -d 'Force new session'

complete -c dev -n '__fish_seen_subcommand_from rm' -a '(dev --_session-names 2>/dev/null)' -d 'Session'

complete -c dev -n '__fish_seen_subcommand_from completions' -a 'bash zsh fish' -d 'Shell type'

complete -c dev -n 'not __fish_seen_subcommand_from rm completions ls' -F
"#;

#[derive(Parser)]
#[command(name = "dev", about = "Dev session manager (nvim + opencode + zsh in tmux)", long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,

    #[arg(short = 'n', help = "Force new session even if one exists")]
    new_session: bool,

    #[arg(value_hint = ValueHint::AnyPath, help = "Path to open (directory or file)")]
    path: Option<String>,
}

#[derive(Subcommand)]
enum Commands {
    #[command(visible_alias = "--list", about = "List all dev sessions")]
    Ls,
    #[command(visible_alias = "kill", about = "Kill a dev session")]
    Rm {
        #[arg(help = "Session name to kill")]
        name: String,
    },
    #[command(about = "Generate shell completion script")]
    Completions {
        #[arg(value_enum, help = "Shell type")]
        shell: ShellKind,
    },
}

#[derive(clap::ValueEnum, Clone, Copy)]
enum ShellKind {
    Bash,
    Zsh,
    Fish,
}

fn main() {
    let args: Vec<String> = std::env::args().collect();

    if args.len() == 2 && args[1] == "--_session-names" {
        for name in session::get_session_names() {
            println!("{}", name);
        }
        return;
    }

    let cli = Cli::parse();

    match cli.command {
        Some(Commands::Ls) => session::cmd_ls(),
        Some(Commands::Rm { name }) => session::cmd_kill(&name),
        Some(Commands::Completions { shell }) => cmd_completions(shell),
        None => {
            if let Some(path) = cli.path {
                session::cmd_create(&path, cli.new_session);
            } else {
                Cli::command().print_help().unwrap();
            }
        }
    }
}

fn cmd_completions(shell: ShellKind) {
    let script = match shell {
        ShellKind::Bash => BASH_COMPLETION,
        ShellKind::Zsh => ZSH_COMPLETION,
        ShellKind::Fish => FISH_COMPLETION,
    };
    print!("{}", script);

    eprintln!();
    eprintln!("# To enable completions:");
    match shell {
        ShellKind::Bash => {
            eprintln!("#   echo 'source <(dev completions bash)' >> ~/.bashrc");
            eprintln!("# Then:  source ~/.bashrc");
        }
        ShellKind::Zsh => {
            eprintln!("#   mkdir -p ~/.zsh/completions");
            eprintln!("#   dev completions zsh > ~/.zsh/completions/_dev");
            eprintln!("#   echo 'fpath=(~/.zsh/completions $fpath)' >> ~/.zshrc");
            eprintln!("# Then:  source ~/.zshrc");
        }
        ShellKind::Fish => {
            eprintln!("#   dev completions fish | source");
            eprintln!("# For persistence:");
            eprintln!("#   dev completions fish > ~/.config/fish/completions/dev.fish");
        }
    }
}
