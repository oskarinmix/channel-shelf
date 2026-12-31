//! Manual check against the real YouTube, without a key:
//! `cargo run -p channel-shelf-core --example live_check -- @Fireship @midudev`

use channel_shelf_core::{
    Error, FeedQuery, Result, Scope, Sort, Store, Tab, http::Client, now, sync, youtube,
};

fn main() -> Result<()> {
    let http = Client::new();
    let store = Store::open_in_memory()?;
    let category = store.create_category("Live check")?;
    let list = store.create_list(category, "Arguments")?;

    for argument in std::env::args().skip(1) {
        for reference in youtube::parse_inputs(&argument) {
            let channel = youtube::resolve(&http, &reference?, None)?;
            println!(
                "{} {} handle={:?} avatar={}",
                channel.id,
                channel.title,
                channel.handle,
                channel.avatar_url.is_some()
            );
            store.add_channel(list, &channel)?;
        }
    }

    let channels = store.channels_in(&Scope::All)?;
    if channels.is_empty() {
        return Err(Error::BadInput("pass at least one handle".into()));
    }
    let report = sync::refresh(&http, &store, &channels, None, now(), &|done, total| {
        println!("refreshed {done}/{total}");
    });
    println!("new videos: {}", report.new_videos);
    for failure in report.failures {
        println!("failed: {}: {}", failure.channel, failure.error);
    }

    for channel in channels {
        println!("\n{}", channel.title);
        let mut query = FeedQuery::new(Scope::Channel(channel.id));
        for tab in [Tab::All, Tab::Videos, Tab::Shorts, Tab::Live] {
            query.tab = tab;
            println!("  {tab:?}: {}", store.feed(&query, now())?.len());
        }
        query.tab = Tab::All;
        query.sort = Sort::MostViewed;
        for video in store.feed(&query, now())?.iter().take(3) {
            println!(
                "  {:>10} {:?} {}",
                video.views.unwrap_or(0),
                video.kind,
                video.title
            );
        }
    }
    Ok(())
}
