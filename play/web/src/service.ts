import type {ApiError, ChoiceCommand, Envelope, NewBattleCommand, ReviewCommand} from './contract';
import {decodeApiError, decodeEnvelope} from './decode';

export interface StreamListener {
  onEnvelope(envelope: Envelope): void;
  /** Every event that happened before the page connected has been delivered. */
  onLive(): void;
  onConnection(connected: boolean): void;
  onUnreadable(reason: string): void;
}

/** Follows the battle for the life of the page. The browser reconnects and resumes by itself. */
export function follow(listener: StreamListener): void {
  const source = new EventSource('/api/events');
  source.addEventListener('open', () => listener.onConnection(true));
  source.addEventListener('error', () => listener.onConnection(false));
  source.addEventListener('live', () => listener.onLive());
  source.addEventListener('message', (message: MessageEvent<string>) => {
    let envelope: Envelope;
    try {
      envelope = decodeEnvelope(message.data);
    } catch (error) {
      source.close();
      listener.onUnreadable(String(error));
      return;
    }
    listener.onEnvelope(envelope);
  });
}

/** Resolves to the refusal, or undefined when the service accepted the command. */
async function post(path: string, command: ChoiceCommand | NewBattleCommand | ReviewCommand): Promise<ApiError | undefined> {
  try {
    const response = await fetch(path, {
      method: 'POST',
      headers: {'Content-Type': 'application/json'},
      body: JSON.stringify(command),
    });
    return response.ok ? undefined : decodeApiError(await response.json());
  } catch {
    return {code: 'unavailable', message: 'The battle service did not answer.'};
  }
}

export const sendChoice = (command: ChoiceCommand) => post('/api/choice', command);
export const startNewBattle = (command: NewBattleCommand) => post('/api/new', command);
export const startReview = (command: ReviewCommand) => post('/api/review', command);
